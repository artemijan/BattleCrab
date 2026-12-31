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
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::space::Movement;
use data::model::components::stats::Vitals;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

pub(crate) fn player_do_die(world: &mut World, player_oid: i32, killer_oid: i32) {
    if crate::game_loop::olympiad::in_match(world, player_oid) {
        if !crate::game_loop::helpers::is_dead(world, player_oid) {
            crate::game_loop::olympiad::matches::fall(world, player_oid);
        }
        return;
    }
    // A summon's kill counts as its owner's for PK, karma, war credit and exp
    // relief; resolved once here so no code below uses the raw id by mistake.
    let raw_killer_oid = killer_oid;
    let killer_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    // 0 means nobody caused the death: no lost-exp reset, drop or exp penalty.
    let has_killer = raw_killer_oid != 0;
    // Asked before death, because buffs are not applied to the dead.
    if !crate::game_loop::helpers::is_dead(world, player_oid) {
        super::shilens_breath::on_death(world, player_oid, raw_killer_oid);
    }
    {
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
        crate::game_loop::combat::clear_player_ai(world, player_oid);
        crate::game_loop::combat::forget_queued_actions(world, player_oid);
        crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    }
    if has_killer && let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.lost_exp_on_death = 0;
    }
    crate::game_loop::skills::effects::fire_kill_triggers(world, raw_killer_oid, player_oid);
    crate::game_loop::skills::cast::abort_cast(world, player_oid);

    stop_effects_on_death(world, player_oid);
    charm_of_courage_on_death(world, player_oid);
    battleground_death_syndrome(world, player_oid);

    crate::game_loop::skills::cubic::stop_cubics(world, player_oid);

    crate::game_loop::npc::doppelganger::remove_all_of(world, player_oid);

    crate::game_loop::skills::cubic::clear_agathion(world, player_oid);

    crate::game_loop::servitor::on_owner_death(world, player_oid);

    crate::game_loop::space::water::stop_water_task(world, player_oid);

    crate::game_loop::admin::mounts::stop_feed(world, player_oid);

    crate::game_loop::npc::fake_player::on_player_killed(world, player_oid, raw_killer_oid);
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
    if world.objects.has_component::<Player>(&killer_oid) {
        crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, player_oid);
        crate::game_loop::combat::pvp::pay_kill_reward(world, killer_oid, player_oid);
        (world.script_hooks.on_player_killed)(world, raw_killer_oid, player_oid);
    }

    // Losing a cursed weapon or a combat flag replaces the item drop and the
    // exp penalty.
    let was_cursed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    if !has_killer {
    } else if was_cursed {
        crate::game_loop::items::cursed_weapon::on_wielder_death(world, player_oid, killer_oid);
    } else if crate::game_loop::npc::teleporter::has_combat_flag(world, player_oid) {
        crate::game_loop::fort::flags::drop_flag(world, player_oid);
    } else if world
        .objects
        .get_component::<Player>(&killer_oid)
        .is_none_or(|p| p.cursed_weapon_equipped_id == 0)
    {
        on_die_drop_item(world, player_oid, raw_killer_oid);

        // A siege zone counts as PvP only while its siege runs.
        let inside_pvp_zone = crate::game_loop::combat::pvp::inside_pvp_zone(world, player_oid);
        if !inside_pvp_zone && world.objects.has_component::<Player>(&killer_oid) {
            crate::game_loop::clans::clan_war_on_kill(world, killer_oid, player_oid);
        }
        if !inside_pvp_zone && !crate::game_loop::events::tvt::is_on_event(world, player_oid) {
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

    crate::game_loop::events::on_player_death(world, player_oid, killer_oid);

    crate::game_loop::space::instances::arm_eject_on_death(world, player_oid);
}

/// Passive entries are skipped: grade-penalty passives share the `Buffs` vec,
/// and dropping them would unwind their stats.
#[cfg(test)]
pub(crate) fn stop_effects_on_death_for_test(world: &mut World, player_oid: i32) {
    stop_effects_on_death(world, player_oid);
}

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

    crate::game_loop::skills::effects::stop_effects_on_death(
        world,
        player_oid,
        effect_flag::NOBLESS_BLESSING | effect_flag::RESURRECTION_SPECIAL,
    );
}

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
                i32::from(sm_ids::YOUR_CHARM_OF_COURAGE_IS_TRYING_TO_RESURRECT_YOU_WOULD_YOU_LIKE_TO_RESURRECT_NOW),
                &[],
                60_000,
                0,
            ),
        );
    }
    helpers::send_etc_status_update(world, player_oid);
}

pub(crate) fn is_lucky(world: &World, player_oid: i32) -> bool {
    const LUCKY_SKILL_ID: i32 = 194;
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.level <= 9)
        && has_buff(world, player_oid, LUCKY_SKILL_ID)
}

fn reduce_exp_lost_mul(world: &World, player_oid: i32, killer_oid: Option<i32>) -> f64 {
    use data::model::stats::Stat;
    let Some(killer) = killer_oid else {
        return 1.0;
    };
    let template = world
        .objects
        .get_component::<data::model::npc::Npc>(&killer)
        .and_then(|n| world.data.npc_data.get(n.npc_id));
    let stat = if template.is_some_and(data::npc_data::NpcTemplate::is_raid) {
        Stat::ReduceExpLostByRaid
    } else if template.is_some_and(data::npc_data::NpcTemplate::is_monster) {
        Stat::ReduceExpLostByMob
    } else if crate::game_loop::helpers::is_playable(world, killer) {
        Stat::ReduceExpLostByPvp
    } else {
        return 1.0;
    };
    crate::game_loop::helpers::stat_value(world, player_oid, stat, 1.0)
}

pub(crate) fn apply_death_exp_penalty(world: &mut World, player_oid: i32) {
    apply_death_exp_penalty_ex(world, player_oid, false, None);
}

pub(crate) fn apply_death_exp_penalty_ex(
    world: &mut World,
    player_oid: i32,
    at_war_with_killer: bool,
    killer_oid: Option<i32>,
) {
    if is_lucky(world, player_oid) {
        return;
    }
    let (level, exp) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        (p.level, p.exp)
    };
    let max_level = i32::from(world.data.experience.max_level);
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
    let mut percent = percent * reduce_exp_lost_mul(world, player_oid, killer_oid);
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0)
    {
        percent *= world.cfg.rates.rate_karma_exp_lost;
    }
    let mut lost = ((hi - lo).to_f64() * percent / 100.0).round().to_i64();
    lost = lost.min((hi - lo) / 10);
    if at_war_with_killer {
        lost /= 4;
    }

    let can_delevel =
        world.cfg.character.player_delevel && level > world.cfg.character.delevel_minimum;
    if !can_delevel {
        lost = lost.min(exp - world.data.experience.exp_for_level(level));
    }
    lost = lost.min(exp - 1).max(0);
    if lost == 0 {
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.lost_exp_on_death = 0;
        }
        return;
    }

    let new_exp = exp - lost;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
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
