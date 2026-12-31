use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::enchant_sub_level;
use commons::number::ToNumber;
use data::model::components;
use data::npc_data::NpcTemplate;

use data::model::Player;

use crate::game_loop::world::World;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// The over-hit bonus is the excess damage as a share of the victim's max HP,
/// capped at 25%; 0 for anyone but the over-hit attacker.
pub(crate) fn overhit_bonus(world: &mut World, npc_oid: i32, attacker_oid: i32, exp: f64) -> f64 {
    use data::model::components::combat::Overhit;
    let Some(oh) = world.objects.get_component::<Overhit>(&npc_oid).copied() else {
        return 0.0;
    };
    let player = crate::game_loop::servitor::owner_of(world, oh.attacker).unwrap_or(oh.attacker);
    if player != attacker_oid {
        return 0.0;
    }
    let max_hp = world
        .objects
        .get_component::<components::stats::Vitals>(&npc_oid)
        .map_or(0.0, |v| f64::from(v.max_hp));
    if max_hp <= 0.0 {
        return 0.0;
    }
    let percentage = ((oh.damage * 100.0) / max_hp).min(25.0);
    helpers::send_sm_bare_to_player(world, attacker_oid, sm_ids::OVER_HIT);
    helpers::send_to_player(
        world,
        attacker_oid,
        network::server_packets::ex_magic_attack_info(
            oh.attacker,
            npc_oid,
            network::server_packets::magic_attack_info::OVERHIT,
        ),
    );
    (percentage / 100.0) * exp
}

/// A monster kill costs vitality and a boss kill restores it. `is_raid`
/// includes raid minions and only picks the divisor, so a minion is still
/// charged.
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
    let delta = if t.is_raid() { -delta } else { delta };
    crate::game_loop::character::vitality::update_vitality_points(
        world, player_oid, delta, true, false,
    );
}

/// `use_bonuses` is true for ordinary kills and false for quest rewards and
/// `//add_exp_sp`. While fishing the rod's multipliers replace the vitality
/// one.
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

    // A nearby pet takes its cut out of the owner's award, after the bonuses.
    let (owner_ratio, pet_exp, pet_sp) =
        crate::game_loop::servitor::split_exp_with_pet(world, player_oid, add_exp, add_sp);
    if pet_exp > 0.0 || pet_sp > 0.0 {
        crate::game_loop::servitor::add_pet_exp(world, player_oid, pet_exp, pet_sp);
    }
    add_exp *= owner_ratio;
    add_sp *= owner_ratio;

    let (exp, sp) = (add_exp.round().to_i64(), add_sp.round().to_i64());

    let exp_added = !exp_gain_off(world, player_oid);
    if exp_added {
        crate::game_loop::skills::effects::souls::on_exp_gained(world, player_oid, exp);
        crate::game_loop::skills::effects::support::on_exp_gained(world, player_oid, exp);
    }

    let max_level = i32::from(world.data.experience.max_level);
    let cap = exp_cap(world, player_oid);
    let sp_ceiling = world.cfg.character.sp_ceiling();
    let (old_level, new_exp, sp_added) = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        if exp_added {
            p.exp = p.exp.saturating_add(exp.max(0)).min(cap);
        }
        let sp_added = sp >= 0 && p.sp < sp_ceiling;
        if sp_added {
            p.sp = p.sp.saturating_add(sp).min(sp_ceiling);
        }
        (p.level, p.exp, sp_added)
    };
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
                SmParam::Long((add_exp - base_exp).round().to_i64()),
                SmParam::Long(sp),
                SmParam::Long((add_sp - base_sp).round().to_i64()),
            ],
        );
    }

    if !exp_added {
        return;
    }
    // Karma is worked off by the uncapped amount asked for, not by what the
    // level cap let through.
    reduce_karma_for_exp(world, player_oid, exp);

    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
}

pub(crate) fn exp_gain_off(world: &World, player_oid: i32) -> bool {
    helpers::player_var(world, player_oid, "EXPOFF") == Some("true")
        && world
            .objects
            .get_component::<components::stats::Vitals>(&player_oid)
            .is_none_or(|v| !v.dead)
}

fn can_gain_exp(world: &World, player_oid: i32) -> bool {
    world
        .comp_opt::<Player>(player_oid)
        .is_none_or(|p| p.access_level_def(&world.data).gain_exp)
}

fn exp_cap(world: &World, player_oid: i32) -> i64 {
    let max_level = i32::from(world.data.experience.max_level);
    // A subclass has a lower level ceiling, applied as an exp cap one point
    // short of the next level; a dual class is not held to it.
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
        let sum = p.exp.saturating_add(value);
        if sum < 0 {
            return;
        }
        p.exp = sum.min(cap.max(p.exp));
        (p.level, p.exp)
    };
    reduce_karma_for_exp(world, player_oid, value);
    let max_level = i32::from(world.data.experience.max_level);
    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
}

/// Earning exp works a PK's reputation back toward 0. Exempt: the bearer of a
/// cursed weapon, whose karma is the weapon's, and an ordinary player (not a
/// GM) in a `PvP` zone.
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
        && crate::game_loop::combat::pvp::inside_pvp_zone(world, player_oid)
    {
        return;
    }
    let karma_lost = calculate_karma_lost(world, level, exp.to_f64());
    if karma_lost <= 0 {
        return;
    }
    crate::game_loop::combat::pvp::set_reputation(
        world,
        player_oid,
        (reputation + karma_lost).min(0),
    );
    crate::game_loop::combat::pvp::update_pvp_title_and_color(world, player_oid, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// The rate divides the exp before the per-level divisor, so raising `RateXp`
/// with `RateKarmaLost = -1` does not speed up karma loss.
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
    ((scaled / mul) / 30.0).to_i32()
}

/// Both lines report the amounts asked for, and either may read 0. Never takes
/// the last point of exp, and does not delevel at or under `DelevelMinimum`.
pub(crate) fn remove_exp_and_sp(
    world: &mut World,
    player_oid: i32,
    exp: i64,
    sp: i64,
    send_message: bool,
) {
    let max_level = i32::from(world.data.experience.max_level);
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

fn apply_level_change(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    if new_level != old_level {
        add_level(world, player_oid, old_level, new_level);
        notify_new_skills(world, player_oid, old_level);
        return;
    }
    crate::game_loop::character::player_info::send_user_info(world, player_oid);
}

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

pub(crate) fn cap_level(world: &World, level: i32) -> i32 {
    let table_max = i32::from(world.data.experience.max_level);
    if table_max > 1 {
        level.clamp(1, table_max - 1)
    } else {
        level.max(1)
    }
}

pub(crate) fn add_level(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    apply_level(world, player_oid, new_level, true);
    crate::game_loop::admin::transforms::on_transform_level_up(world, player_oid);
    let level = helpers::level_of(world, player_oid).unwrap_or(new_level);
    crate::game_loop::quests::dispatch::notify_level_changed(world, player_oid, old_level, level);
    crate::game_loop::clans::mission::on_level_changed(world, player_oid);
    crate::game_loop::social::mentoring::on_level_changed(world, player_oid);
}

pub(crate) fn set_level(world: &mut World, player_oid: i32, new_level: i32) {
    apply_level(world, player_oid, new_level, false);
}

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

fn apply_level(world: &mut World, player_oid: i32, new_level: i32, via_add_level: bool) {
    let new_level = cap_level(world, new_level);
    // A dead character's HP and MP cannot be set.
    let refill_hp_mp = via_add_level && !helpers::is_dead(world, player_oid);
    let leveled_up = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        let up = new_level > p.level;
        p.level = new_level;
        up
    };
    {
        let data = &world.data;
        let Some((p, mut vitals, mut pvitals, base, mods, inventory, mut speeds, mut combat)) =
            world.objects.get_many_mut::<(
                &mut Player,
                &mut components::stats::Vitals,
                &mut components::stats::PlayerVitals,
                &components::stats::BaseStats,
                &components::stats::StatModifiers,
                &data::model::inventory::Inventory,
                &mut components::stats::Speeds,
                &mut data::model::components::stats::CombatStats,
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
            data::model::max_vitals::calc_max_hp(data, &t, base, p.level, Some(inventory), mods)
                .to_i32();
        vitals.max_mp =
            data::model::max_vitals::calc_max_mp(data, &t, base, p.level, Some(inventory), mods)
                .to_i32();
        pvitals.max_cp =
            data::model::max_vitals::calc_max_cp(data, &t, base, p.level, mods).to_i32();
        if leveled_up && refill_hp_mp {
            vitals.cur_hp = f64::from(vitals.max_hp);
            vitals.cur_mp = f64::from(vitals.max_mp);
        } else {
            vitals.cur_hp = vitals.cur_hp.min(f64::from(vitals.max_hp));
            vitals.cur_mp = vitals.cur_mp.min(f64::from(vitals.max_mp));
        }
        pvitals.cur_cp = if leveled_up {
            f64::from(pvitals.max_cp)
        } else {
            pvitals.cur_cp.min(f64::from(pvitals.max_cp))
        };
        p.recalculate_stats(data, base, mods, inventory, &mut speeds, &mut combat);
    }

    reward_skills(world, player_oid);

    check_player_skills(world, player_oid);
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
                    vitals.cur_hp.to_i32(),
                ),
                (server_packets::status_update_type::MAX_MP, vitals.max_mp),
                (
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp.to_i32(),
                ),
                (server_packets::status_update_type::MAX_CP, pvitals.max_cp),
                (
                    server_packets::status_update_type::CUR_CP,
                    pvitals.cur_cp.to_i32(),
                ),
            ],
        ),
    );
    // The party window's status update carries no level, so the whole row is
    // re-sent.
    crate::game_loop::party::notify_party_all(world, player_oid);
    if via_add_level {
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn reward_skill_grants(
    data: &data::GameData,
    cfg: &data::config::CharacterConfig,
    class_id: i32,
    race: i32,
    level: i32,
    known: &rustc_hash::FxHashMap<i32, i32>,
    is_gm: bool,
    dual_class_active: bool,
    replaced: &dyn Fn(i32) -> bool,
) -> (Vec<(i32, i32)>, Vec<i32>) {
    if cfg.auto_learn_skills {
        let learner = data::skill_tree::Learner {
            class_id,
            level,
            known,
            awakened: data.categories.contains("SIXTH_CLASS_GROUP", class_id)
                && (race != data::enums::Race::Ertheia.ordinal() || dual_class_active),
        };
        let race_enum = data::enums::Race::from_ordinal(race);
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
    let learner = data::skill_tree::Learner {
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

pub(crate) fn race_skill_grants(
    data: &data::GameData,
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

pub(crate) fn stop_replaced_toggles(world: &mut World, player_oid: i32, granted: &[(i32, i32)]) {
    for &(id, lvl) in granted {
        let replaces_running = world.data.skill_data.get(id, lvl).is_some_and(|s| {
            s.operate_type == data::model::skill::target::OperateType::Toggle && !s.necessary_toggle
        }) && crate::game_loop::skills::abnormal::has_buff(
            world, player_oid, id,
        );
        if replaces_running {
            crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, id);
        }
    }
}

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
    let replaced = crate::game_loop::skills::replaced_skills(world, player_oid);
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
    granted.retain(|(id, _)| !replaced.contains(id));
    for id in removed {
        crate::game_loop::skills::remove_player_skill(world, player_oid, id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, player_oid, id);
    }
    crate::game_loop::items::check_item_restriction(world, player_oid);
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
    if world.cfg.character.auto_learn_skills {
        stop_replaced_toggles(world, player_oid, &granted);
    }
    // A raise of a skill a transform currently grants goes under the
    // transform's level, so it survives the untransform.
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
        let sub = enchant_sub_level(world, player_oid, id);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, player_oid, id, lvl, sub,
        );
    }
    if world.cfg.character.auto_learn_skills
        && let Some(client_id) = helpers::client_for_player(world, player_oid)
    {
        let count = new_skill_count(&granted, &known);
        if count == 0 {
            return;
        }
        if let Some(shortcuts) = world
            .objects
            .get_component::<data::model::components::player::Shortcuts>(&player_oid)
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
    let _ = char_id;
    for &(skill_id, action) in &changes {
        match action {
            Some(new_level) => {
                skills.insert(skill_id, new_level);
            }
            None => {
                skills.remove(&skill_id);
            }
        }
    }
    changes
}

pub(crate) fn check_player_skills(world: &mut World, player_oid: i32) {
    let (class_id, level, mut known) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        // A GM keeps the skills its level no longer reaches.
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
                );
            }
            None => crate::game_loop::client::shortcuts::remove_skill_shortcuts(
                world, player_oid, skill_id,
            ),
        }
    }
    recompute_passives_after_skill_change(world, player_oid, &changes);
}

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
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
}
