use super::player_receive::transfer_damage_to_player;
use super::{DamageHit, damage_taken, fire_damage_events, gm_cannot_give_damage};
use crate::game_loop::combat::attacker_display_name;
use crate::game_loop::net::broadcast;
use crate::game_loop::quests::DamageReturn;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::stats::Speeds;
use data::model::components::stats::Vitals;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
use data::model::npc::{AggroList, Npc};
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// Returns the amount `sendDamageMessage` reports, or `None` when no damage
/// message is due.
pub(crate) fn npc_receive_damage(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    if helpers::is_dead(world, npc_oid) {
        return None;
    }
    if crate::game_loop::events::underground_coliseum::is_tower(world, npc_oid) {
        uc_tower_reduce_current_hp(world, npc_oid, attacker_oid, damage);
        return None;
    }
    if crate::game_loop::skills::cast::target::is_artefact(world, npc_oid) {
        return None;
    }
    let auto_attack = !hit.skill;
    if crate::game_loop::skills::trap::is_trap(world, npc_oid) {
        return Some(damage);
    }
    (world.script_hooks.on_npc_attacked)(world, npc_oid);
    crate::game_loop::fort::commander_was_hit(world, npc_oid, attacker_oid);
    let (level, folk) = world
        .objects
        .get_component::<Npc>(&npc_oid)?
        .template(&world.data)
        .map_or((1, false), |t| (t.level, t.has_folk_status()));
    if !folk {
        crate::game_loop::combat::duel::interrupt_on_npc_hit(world, npc_oid, attacker_oid);
    }
    let now = world.tick;
    // An advanced HQ takes half at the HP cut only: the events, the cap and the
    // damage message see the whole hit.
    let hp_divisor = hp_divisor(world, npc_oid);

    crate::game_loop::party::command_channel::on_raid_attacked_loot_rights(
        world,
        npc_oid,
        attacker_oid,
    );

    let hate_attack_mul = if auto_attack {
        helpers::stat_mul(world, attacker_oid, data::model::stats::Stat::HateAttack)
    } else {
        1.0
    };
    let mut became_running = false;
    let mut think_now = false;
    let mut attacked_reflex = false;
    let core_ai_disabled = world
        .objects
        .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid);
    let mut died = false;
    let summon_retaliates = !world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    let friendly_victim = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.friendly_ai(&world.data));
    let attacker_ignored = friendly_victim
        && (helpers::is_playable(world, attacker_oid)
            || world
                .objects
                .get_component::<Npc>(&attacker_oid)
                .is_some_and(|n| n.friendly_ai(&world.data)));
    let trap_hit = crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid);
    // Faction call before this blow's hate and before the attacker goes on the
    // attack-by list.
    let summon_victim = world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    if !folk && !friendly_victim && !summon_victim && attacker_oid != npc_oid {
        npc::ai::faction::faction_call_on_attacked(world, npc_oid, attacker_oid, false);
    }
    // An untargetable NPC summoned by a player hands the hate and damage to
    // that player.
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    // Hate is amplified by `HATE_ATTACK` only for auto-attacks, never for a
    // skill.
    let hate = ((damage.to_i64() * 100 / i64::from(level + 7)).to_f64() * hate_attack_mul).trunc();
    // Traps tally damage but no hate; any other blow whose hate is 0 still adds
    // 1.
    let hate = if trap_hit {
        0.0
    } else if hate == 0.0 {
        1.0
    } else {
        hate
    };
    // Only the hate and damage tally are refused: the reflex still runs, and
    // with no hate the next think goes back to active.
    let spared = crate::game_loop::npc::fake_player::spares(world, npc_oid, attacker_oid);
    let refuse_fresh = spared
        || crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, 1.0);
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        crate::game_loop::npc::walkers::stop_by_attack(world, npc_oid);
    }
    let refuse_blow = spared
        || crate::game_loop::siege::defender_refuses_hate(
            world,
            npc_oid,
            attacker_oid,
            damage.trunc(),
            hate,
        );
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        let (mut aggro, mut ai, speeds) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi, &Speeds)>(&npc_oid)?;
        let fresh = !aggro.0.contains_key(&attacker_oid);
        let reflex = !friendly_victim && summon_retaliates && !trap_hit;
        if reflex && fresh && !refuse_fresh {
            aggro.0.entry(holder).or_default().hate += 1.0;
        }
        let most_hated = aggro.most_hated();
        // The damage tally is kept either way: it decides kill credit.
        if !refuse_blow {
            let entry = aggro.0.entry(holder).or_default();
            entry.damage += damage.trunc();
            if friendly_victim || reflex {
                entry.hate += hate;
            }
        }
        if reflex {
            if ai.global_aggro < 0 {
                ai.global_aggro = 0;
            }
            ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
            became_running = !speeds.running;
            if !core_ai_disabled {
                think_now = attack_intention_on_attacked(&mut ai, attacker_oid, most_hated);
            }
            attacked_reflex = true;
        }
    }
    if became_running {
        npc::ai::set_running(world, npc_oid);
    }
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }

    guards_follow(world, npc_oid, attacker_oid, folk);
    defenders_follow(world, npc_oid, attacker_oid);

    let is_monster =
        npc::npc_template(world, npc_oid).is_some_and(data::npc_data::NpcTemplate::is_monster);
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }
    if attacked_reflex {
        crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
    }
    // The raid curse comes after `add_damage`, so the hit that earns it still
    // lands.
    crate::game_loop::npc::bosses::raid_curse::on_raid_attacked(world, npc_oid, attacker_oid);
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }

    // Damage events fire after the hate is added, so a trigger already sees it.
    let damage = match fire_damage_events(world, attacker_oid, npc_oid, damage, hit) {
        Some(DamageReturn::Terminate) => {
            notify_quest_attack(world, npc_oid, attacker_oid, damage);
            return None;
        }
        Some(DamageReturn::Override(d)) => d,
        None => damage,
    };
    let hp_damage = damage_taken(world, attacker_oid, npc_oid, damage, hit);
    // An HP-blocked NPC keeps its HP but has still been attacked.
    if helpers::is_dead(world, npc_oid) {
        return Some(hp_damage);
    }
    let reduce = hp_damage / hp_divisor;
    let value = if summon_victim {
        transfer_damage_to_player(world, npc_oid, attacker_oid, reduce)
    } else {
        reduce
    };
    let blocked = folk
        || (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, npc_oid))
        || gm_cannot_give_damage(world, attacker_oid);
    // A DoT tick alone does not wake a sleeping mob.
    if !hit.dot && !blocked {
        crate::game_loop::skills::effects::stop_effects_on_damage(world, npc_oid);
        crate::game_loop::skills::effects::try_break_stun(world, npc_oid);
        crate::game_loop::skills::effects::try_break_real_target(world, npc_oid);
    }
    let undying = crate::game_loop::combat::damage_message::is_undying(world, npc_oid);
    let hp_before = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return Some(hp_damage);
        };
        let hp_before = vitals.cur_hp;
        // A champion takes divided damage rather than having more HP; hate
        // above uses the undivided amount.
        if !blocked {
            died = super::cut_hp(vitals, value, undying);
        }
        hp_before
    };
    settle_overhit(world, npc_oid, attacker_oid, value, hp_before, died);
    if !hit.dot {
        pet_damage_notice(world, npc_oid, attacker_oid, reduce);
    }
    if !died
        && world
            .objects
            .get_component::<data::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| !l.defending)
    {
        crate::game_loop::servitor::avoid_attack(world, npc_oid, attacker_oid);
    }
    if !died
        && world
            .objects
            .get_component::<data::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| l.defending)
        && (!hit.dot
            || world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&npc_oid))
    {
        crate::game_loop::servitor::all_servitors_defend(world, npc_oid, attacker_oid);
    }
    if let Some(npc_id) = npc::npc_id_of(world, npc_oid) {
        if npc_id == crate::game_loop::npc::bosses::core_boss::CORE {
            crate::game_loop::npc::bosses::core_boss::on_core_attacked(world, npc_oid);
        }
        if npc_id == crate::game_loop::npc::bosses::baium::BAIUM {
            npc::bosses::combat::anti_strider(world, npc_oid, attacker_oid);
            crate::game_loop::npc::bosses::baium::on_baium_damage(
                world,
                npc_oid,
                attacker_oid,
                damage.to_i32(),
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::antharas::ANTHARAS {
            crate::game_loop::npc::bosses::antharas::on_antharas_damage(
                world,
                npc_oid,
                attacker_oid,
                damage.to_i32(),
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
            crate::game_loop::npc::bosses::valakas::on_valakas_attacked(
                world,
                npc_oid,
                attacker_oid,
            );
        }
        if world
            .objects
            .has_component::<data::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
            crate::game_loop::npc::bosses::sailren::on_wave_mob_attacked(world, player);
        }
        if npc_id == crate::game_loop::npc::bosses::orfen::ORFEN {
            crate::game_loop::npc::bosses::orfen::on_orfen_attacked(world, npc_oid, attacker_oid);
        } else if npc_id == crate::game_loop::npc::bosses::orfen::RIBA_IREN {
            crate::game_loop::npc::bosses::orfen::on_riba_iren_attacked(world, npc_oid);
        }
    }

    // A `Folk` takes no HP or hate, but scripts that asked to hear it being
    // struck still do.
    notify_quest_attack(world, npc_oid, attacker_oid, damage);
    let Some(region) = position::region_cell_of(world, npc_oid) else {
        return Some(hp_damage);
    };

    if died {
        npc::death::npc_do_die(world, npc_oid, attacker_oid);
        return Some(hp_damage);
    }
    if blocked {
        return Some(hp_damage);
    }
    let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        helpers::instance_of(world, npc_oid),
        &server_packets::status_update(npc_oid, helpers::is_playable(world, npc_oid), 0, &updates),
    );
    Some(hp_damage)
}

fn hp_divisor(world: &World, npc_oid: i32) -> f64 {
    let cfg = &world.cfg.champion;
    let is_champion = cfg.enable
        && world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.champion);
    if is_champion && cfg.hp != 0 {
        f64::from(cfg.hp)
    } else if world
        .objects
        .has_component::<data::model::components::player::AdvancedHeadquarter>(&npc_oid)
    {
        2.0
    } else {
        1.0
    }
}

fn guards_follow(world: &mut World, npc_oid: i32, attacker_oid: i32, folk: bool) {
    if !folk
        && attacker_oid != npc_oid
        && world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.is_guard(&world.data))
    {
        let mut guards = vec![npc_oid];
        if let (Some(region), Some(pos)) = (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            guards.extend(npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_guard,
            ));
        }
        for guard in guards {
            npc::minions::add_hate(world, guard, attacker_oid, 10.0);
        }
    }
}

fn defenders_follow(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    let is_defender =
        |world: &World, oid: i32| world.comp_is::<Npc>(oid, |n| n.is_defender(&world.data));
    if attacker_oid != npc_oid && is_defender(world, npc_oid) && !is_defender(world, attacker_oid) {
        let defenders = match (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            (Some(region), Some(pos)) => npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_defender,
            ),
            _ => Vec::new(),
        };
        for defender in defenders {
            npc::minions::add_hate(world, defender, attacker_oid, 10.0);
        }
    }
}

/// Replaces the whole damage path: no events, cap, hate, block tests or
/// message; the amount is the raw one.
fn uc_tower_reduce_current_hp(world: &mut World, npc_oid: i32, attacker_oid: i32, amount: f64) {
    if crate::game_loop::events::underground_coliseum::tower_refuses_hit(
        world,
        npc_oid,
        attacker_oid,
    ) {
        return;
    }
    let changed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return;
        };
        if vitals.dead {
            return;
        }
        if amount < vitals.cur_hp {
            let old_hp = vitals.cur_hp.trunc();
            vitals.cur_hp = (vitals.cur_hp - amount).min(f64::from(vitals.max_hp));
            #[expect(clippy::float_cmp, reason = "Java compares the two exactly")]
            let changed = old_hp != vitals.cur_hp;
            Some(changed)
        } else {
            vitals.cur_hp = 0.0;
            None
        }
    };
    match changed {
        None => npc::death::npc_do_die(world, npc_oid, attacker_oid),
        Some(true) => {
            let Some(region) = position::region_cell_of(world, npc_oid) else {
                return;
            };
            let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
            broadcast::broadcast_near_region_in(
                world,
                region,
                helpers::instance_of(world, npc_oid),
                &server_packets::status_update(npc_oid, false, 0, &updates),
            );
        }
        Some(false) => {}
    }
}

/// `value` is the amount after the damage-taken stats and the champion
/// division.
fn settle_overhit(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    value: f64,
    hp_before: f64,
    died: bool,
) {
    use data::model::components::combat::Overhit;
    if !world.objects.has_component::<Overhit>(&npc_oid) {
        return;
    }
    let excess = value - hp_before;
    if died && value > 0.0 && excess >= 0.0 {
        world.objects.add_components(
            &npc_oid,
            Overhit {
                damage: excess,
                attacker: attacker_oid,
            },
        );
    } else {
        world.objects.remove_component::<Overhit>(&npc_oid);
    }
}

fn pet_damage_notice(world: &World, npc_oid: i32, attacker_oid: i32, value: f64) {
    if !world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&npc_oid)
    {
        return;
    }
    let Some(client_id) = crate::game_loop::servitor::owner_of(world, npc_oid)
        .and_then(|owner| helpers::client_for_player(world, owner))
    else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1,
            &[
                attacker_display_name(world, attacker_oid),
                SmParam::Int(value.to_i32()),
            ],
        ),
    );
}

/// Runs even when a damage listener terminated the hit; a summon's blow counts
/// as its owner's.
fn notify_quest_attack(world: &mut World, npc_oid: i32, attacker_oid: i32, damage: f64) {
    let quest_attacker = if world
        .objects
        .has_component::<data::model::Player>(&attacker_oid)
    {
        Some((attacker_oid, false))
    } else {
        crate::game_loop::servitor::owner_of(world, attacker_oid).map(|owner| (owner, true))
    };
    if let Some((player_oid, is_summon)) = quest_attacker {
        let template_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        let skill_id = world.quest_attack_skill;
        crate::game_loop::quests::notify_attack(
            world,
            player_oid,
            npc_oid,
            template_id,
            skill_id,
            is_summon,
            damage,
        );
    }
}

fn attack_intention_on_attacked(
    ai: &mut NpcAi,
    attacker_oid: i32,
    most_hated: Option<i32>,
) -> bool {
    if ai.intention != NpcIntention::Attack {
        ai.intention = NpcIntention::Attack;
        ai.target = attacker_oid;
        return true;
    }
    if most_hated != Some(ai.target) && ai.target != attacker_oid {
        ai.target = attacker_oid;
        return true;
    }
    false
}

pub(crate) const ATTACK_TIMEOUT_TICKS: u64 = 1200;

/// The aggro and wake half of the damage path, for non-damaging offensive
/// effects (Spoil).
pub(crate) fn npc_wake_on_attacked(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    if helpers::is_dead(world, npc_oid) || npc_oid == attacker_oid {
        return;
    }
    let now = world.tick;
    let hate = if crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid) {
        0.0
    } else {
        1.0
    };
    let refused =
        crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, hate);
    let core_ai_disabled = world
        .objects
        .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid);
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    let think_now = {
        let Some((mut aggro, mut ai)) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi)>(&npc_oid)
        else {
            return;
        };
        if !refused && !aggro.0.contains_key(&attacker_oid) {
            aggro.0.entry(holder).or_default().hate += hate;
        }
        if ai.global_aggro < 0 {
            ai.global_aggro = 0;
        }
        ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
        let most_hated = aggro.most_hated();
        !core_ai_disabled && attack_intention_on_attacked(&mut ai, attacker_oid, most_hated)
    };
    npc::ai::set_running(world, npc_oid);
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }
    npc::minions::on_assist(world, npc_oid, attacker_oid);
    crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
}
