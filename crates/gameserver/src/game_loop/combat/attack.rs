use super::apply_attack_damage;
use super::apply_door_damage;
use super::combatant;
use super::crit_damage_auto;
use super::crit_rate_position_mul;
use super::defence_crit_rate;
use super::is_npc_oid;
use super::refresh_attack_stance;
use super::shots_bonus_of;
use super::vitals_of;
use super::wields_two_handed;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};

use crate::model::components::combat::AttackState;
use crate::model::components::combat::Intent;
use crate::model::components::space::Position;
use crate::model::formulas;
use crate::model::inventory::PaperdollSlot;
use crate::model::movement;
use crate::model::movement::get_position;
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Port of `Creature.doAutoAttack` + `generateAttackTargetData`/`generateHit`
/// for the melee single-hit case, shared by players and NPCs: roll the hit
/// now, broadcast `Attack`, land it at `timeToHit` via the scheduler.
pub(crate) fn do_auto_attack(world: &mut World, attacker_oid: i32, target_oid: i32) {
    let Some(attacker) = combatant(world, attacker_oid) else {
        return;
    };
    let Some(target) = combatant(world, target_oid) else {
        return;
    };
    if attacker.dead || target.dead {
        return;
    }
    // `doAutoAttack`: `if (isAttackDisabled() && !isSummon()) return;` —
    // `isDisabled()` is a stun/sleep/paralyze (`hasBlockActions()`) or the
    // physical-attack mute. `AttackRequest` already refuses a *new* attack;
    // this stops a loop that was running when the stun landed from swinging
    // straight through it.
    let is_summon = world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&attacker_oid)
        || world
            .objects
            .has_component::<crate::model::components::summons::PetOf>(&attacker_oid);
    if !is_summon
        && (crate::game_loop::skills::abnormal::is_blocked_from_actions(world, attacker_oid)
            || crate::game_loop::skills::abnormal::is_physical_attack_muted(world, attacker_oid))
    {
        return;
    }
    // ... and `isAttackDisabled()` is also `isAttackingNow()`: a non-playable
    // mid-swing refuses the call. The NPC AIs think on every event, not only
    // on the tick, so without it a guard fighting a monster started a new
    // swing (an `Attack` broadcast, the client restarting the animation)
    // several times a tick.
    let is_playable = is_summon
        || world
            .objects
            .has_component::<crate::model::Player>(&attacker_oid);
    if !is_playable
        && world
            .objects
            .get_component::<AttackState>(&attacker_oid)
            .is_some_and(|st| st.attack_end_tick > world.tick)
    {
        return;
    }

    if refuses_swing(world, attacker_oid, target_oid) {
        return;
    }
    // `stopEffectsOnAction()`: swinging drops Hide, Celestial Shield and the
    // other `removedOnAnyActionExceptMove` buffs — after the refusals above,
    // ahead of the line-of-sight check.
    crate::game_loop::skills::effects::control::stop_effects_on_action(world, attacker_oid);

    // GeoData LOS check (`doAutoAttack`): the object form, so a siege gate or
    // a Holy Artifact is always in sight.
    let seen = match (
        maybe_position(world, attacker_oid),
        maybe_position(world, target_oid),
    ) {
        (Some(a), Some(t)) => crate::game_loop::space::position::can_see_object(
            world,
            attacker_oid,
            &a,
            target_oid,
            &t,
        ),
        _ => true,
    };
    if !seen {
        if let Some(client_id) = helpers::client_for_player(world, attacker_oid) {
            crate::game_loop::helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::CANNOT_SEE_TARGET,
                &[],
            );
        }
        // `getAI().setIntention(ACTIVE)`: IDLE for a player, an NPC's AI back
        // to its scan (as `refuses_swing` does); a summon's order is dropped.
        if world
            .objects
            .has_component::<crate::model::Player>(&attacker_oid)
        {
            super::set_player_idle_intention(world, attacker_oid);
        } else {
            world.objects.remove_component::<Intent>(&attacker_oid);
            if world
                .objects
                .has_component::<crate::model::npc::Npc>(&attacker_oid)
                && !helpers::is_playable(world, attacker_oid)
            {
                npc::ai::set_active_intention(world, attacker_oid);
            }
        }
        return;
    }

    // `if (!weaponItem.isAttackWeapon() && !isGM())`: the corroded fishing
    // rods and the siege / territory flags cannot strike. Only a player holds
    // a weapon item here (`Npc.getActiveWeaponItem` is null). Java keeps the
    // ATTACK intention and nothing thinks again until the next AI event, so
    // the intent stays and `AttackDormant` holds the every-tick think.
    let non_attack_weapon = world
        .objects
        .get_component::<crate::model::Player>(&attacker_oid)
        .filter(|p| !p.is_gm(&world.data))
        .and_then(|_| {
            world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&attacker_oid)
        })
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::RHand))
        .filter(|&rhand| rhand != 0 && !world.data.item_data.is_attack_weapon(rhand));
    if let Some(rhand) = non_attack_weapon {
        let sm = if world.data.item_data.weapon_type(rhand)
            == crate::data::item_data::kinds::WeaponType::FishingRod
        {
            sm_ids::YOU_LOOK_ODDLY_AT_THE_FISHING_POLE_IN_DISBELIEF_AND_REALIZE_THAT_YOU_CAN_T_ATTACK_ANYTHING_WITH_THIS
        } else {
            sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS
        };
        if let Some(client_id) = helpers::client_for_player(world, attacker_oid) {
            helpers::send_sm_and_action_failed(world, client_id, sm, &[]);
        }
        if world.objects.has_component::<Intent>(&attacker_oid) {
            world.objects.add_components(
                &attacker_oid,
                crate::model::components::combat::AttackDormant,
            );
        }
        return;
    }

    // `getActiveWeaponItem()` — a player's or a pet's right hand, null for
    // an NPC or a servitor — and `getAttackType()` (that weapon's type, else
    // the template's base attack type).
    let weapon_id = active_weapon_id(world, attacker_oid);
    let weapon_type = if weapon_id != 0 {
        world.data.item_data.weapon_type(weapon_id)
    } else {
        crate::data::item_data::kinds::WeaponType::None
    };
    let attack_type = super::ranged::attack_type(world, attacker_oid);

    // Ranged weapons run Java's BOW/CROSSBOW gate before the swing: the
    // reload delay for any creature holding one (`weaponItem != null`, so
    // never an NPC: an NPC archer's `BOW` attack type does not wait), then
    // (players only) ammunition and MP.
    if super::ranged::is_ranged(weapon_type)
        && let Err(why) = super::ranged::prepare_ranged_shot(world, attacker_oid, weapon_type)
    {
        super::ranged::report_refusal(world, attacker_oid, why);
        return;
    }

    let time_atk = formulas::timing::calculate_time_between_attacks(attacker.p_atk_spd);
    // Two-handed timing needs the weapon's body part — item kinds are parsed
    // (G5), so check the equipped right hand for SLOT_LR_HAND.
    let two_handed = wields_two_handed(world, attacker_oid);
    // `calculateTimeToHit(timeAtk, getAttackType(), isTwoHanded, …)`: a bow
    // lands late in the swing, a dual weapon's second hit after its first.
    let time_to_hit =
        formulas::timing::calculate_time_to_hit(time_atk, attack_type, two_handed, false);
    let time_to_second_hit =
        formulas::timing::calculate_time_to_hit(time_atk, attack_type, two_handed, true);

    // Face the target (Java `setHeading(calculateHeadingFrom(...))`).
    let heading = movement::calculate_heading(
        (target.x - attacker.x) as f64,
        (target.y - attacker.y) as f64,
    );
    if let Some(pos) = world.objects.get_component_mut::<Position>(&attacker_oid) {
        pos.heading = heading;
    } else if let Some(pos) = world.objects.get_component_mut::<Position>(&attacker_oid) {
        pos.heading = heading;
    }

    // Java `doAttack`: "Always try to charge soulshots" before the swing —
    // the auto-use toggle re-charges the physical shot if the player set one.
    if is_npc_oid(attacker_oid) {
        // A **summon** charges from its owner's Beast shots (Java
        // `Summon.rechargeShots`); a plain monster has no owner and no-ops.
        crate::game_loop::servitor::recharge_shots(world, attacker_oid, true);
    } else if !world
        .objects
        .get_component::<crate::model::Player>(&attacker_oid)
        .is_some_and(|p| p.is_charged_shot(crate::model::ShotType::Soulshots))
    {
        crate::game_loop::items::recharge_shots(world, attacker_oid, true, false, false);
    }

    // `generateAttackTargetData` — one swing can carry several hits, and a
    // **dual** attack type rolls the whole ladder twice (miss, shield, crit,
    // damage), each hit at half damage; the soulshot is consumed by the first
    // non-missing hit and its boost rides the rest of the swing (Java threads
    // `shotConsumed` through `generateHit`).
    let is_dual = matches!(
        attack_type,
        crate::data::item_data::kinds::WeaponType::Dual
            | crate::data::item_data::kinds::WeaponType::DualBlunt
            | crate::data::item_data::kinds::WeaponType::DualDagger
            | crate::data::item_data::kinds::WeaponType::DualFist
    );
    let swing = Swing {
        attacker_oid,
        attacker: &attacker,
        attack_type,
        ranged_weapon: super::ranged::is_ranged(weapon_type),
    };

    // Rolled per hit: (target, miss, crit, damage, ss, blocked).
    let mut rolled: Vec<(i32, bool, bool, i32, bool, bool)> = Vec::new();
    let mut shot_consumed = false;
    for _ in 0..if is_dual { 2 } else { 1 } {
        let (miss, crit, damage, blocked) = roll_hit(
            world,
            &swing,
            (target_oid, &target),
            is_dual,
            &mut shot_consumed,
        );
        rolled.push((target_oid, miss, crit, damage, shot_consumed, blocked));
    }
    // The polearm sweep: each extra target gets a `generateHit` of its own —
    // its own miss, shield, crit and damage rolls against its own defences.
    for extra in sweep_targets(world, attacker_oid, target_oid, weapon_id) {
        let Some(extra_target) = combatant(world, extra) else {
            continue;
        };
        let (miss, crit, damage, blocked) = roll_hit(
            world,
            &swing,
            (extra, &extra_target),
            false,
            &mut shot_consumed,
        );
        rolled.push((extra, miss, crit, damage, shot_consumed, blocked));
    }

    // `Hit.getGrade()`: `(shotConsumed && weapon != null) ?
    // weapon.getItemGrade().ordinal() : 0`, per hit — a hit rolled before the
    // shot was spent carries 0. `ItemGrade` folds S80/S84 into S (5) and
    // R95/R99 into R (6); it has no EVENT grade (Java's `valueOf` returns null
    // there and `ordinal()` would throw), which is sent as 0.
    let weapon_grade = world.data.item_data.get(weapon_id).map_or(0, |t| {
        use crate::data::item_data::kinds::CrystalType;
        match t.crystal_type.plus() {
            CrystalType::R => 6,
            CrystalType::Event => 0,
            other => other.level(),
        }
    });

    let mut hits: Vec<server_packets::AttackHit> = Vec::new();
    for &(hit_target, miss, crit, damage, ss, blocked) in &rolled {
        hits.push(server_packets::AttackHit {
            target_object_id: hit_target,
            damage,
            miss,
            crit,
            soulshot: ss,
            ss_grade: if ss { weapon_grade } else { 0 },
            blocked,
        });
    }

    let now = world.tick;
    // Anything that swings needs the component: it carries both the swing
    // period and the counter an abort invalidates the pending hit with, and a
    // creature that acquired one only lazily could not be aborted mid-swing.
    if !world.objects.has_component::<AttackState>(&attacker_oid) {
        world
            .objects
            .add_components(&attacker_oid, AttackState::default());
    }
    if let Some(st) = world
        .objects
        .get_component_mut::<AttackState>(&attacker_oid)
    {
        st.attack_end_tick = now + ms_to_ticks(time_atk);
        st.finish_cancelled = false;
    }
    // Stamped onto every hit of this swing so an abort can invalidate them.
    let swing_seq = world
        .objects
        .get_component::<AttackState>(&attacker_oid)
        .map_or(0, |st| st.swing_seq);
    for (i, hit) in hits.iter().enumerate() {
        // A dual swing's second roll is its second hit (`onSecondHitTimeForDual`).
        let hit_ms = if is_dual && i == 1 {
            time_to_second_hit
        } else {
            time_to_hit
        };
        world.scheduler.schedule(
            now + ms_to_ticks(hit_ms),
            ScheduledTask::AttackHit {
                swing_seq,
                attacker: attacker_oid,
                target: hit.target_object_id,
                damage: hit.damage,
                miss: hit.miss,
                crit: hit.crit,
            },
        );
    }
    // Swing-end hook (Java's `EVT_READY_TO_ACT` schedule in `doAttack`).
    // Players: fire the action the swing held back, if any. NPCs: re-run the AI
    // think at the swing's end so it re-swings at the weapon's attack rate
    // instead of stalling until the coarse 1 s `AttackableAI` tick — the fix for
    // the "attack, pause a second, attack again" stutter (siege guards & mobs).
    if !is_npc_oid(attacker_oid) {
        world.scheduler.schedule(
            now + ms_to_ticks(time_atk),
            ScheduledTask::AttackFinish {
                object_id: attacker_oid,
                swing_seq,
            },
        );
    } else {
        world.scheduler.schedule(
            now + ms_to_ticks(time_atk),
            ScheduledTask::NpcAttackReady {
                npc_oid: attacker_oid,
            },
        );
    }

    // Broadcast the swing (all of its hits in one packet). The brooch-jewel
    // substitute is a player's only (`attacker.asPlayer()`).
    let soulshot_visual = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&attacker_oid)
        .filter(|_| {
            world
                .objects
                .has_component::<crate::model::Player>(&attacker_oid)
        })
        .map_or(0, crate::model::brooch_jewel::soulshot_visual_substitute);
    let pkt = server_packets::attack(
        attacker_oid,
        soulshot_visual,
        &hits,
        attacker.x,
        attacker.y,
        attacker.z,
        target.x,
        target.y,
        target.z,
    );
    if is_npc_oid(attacker_oid) {
        let Some(region) = position::region_cell_of(world, attacker_oid) else {
            return;
        };
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, attacker_oid),
            &pkt,
        );
    } else {
        broadcast::broadcast_including_self(world, attacker_oid, &pkt);
    }

    // `Creature.doAttack` tail: outside a PVP zone, and not self-targeting, the
    // attacker enters stance and flags against a player target.
    //
    // Java hangs both off `getActingPlayer()`, which is **not** the same as
    // "the attacker is a player": a summon's acting player is its owner, so a
    // pet's swing flags and stances the *owner*. This block used to live in the
    // player-only `else` above, so a summon attacking a player flagged nobody —
    // a player could attack through their pet and never go purple, leaving the
    // victim unable to retaliate without taking the karma.
    //
    // A plain monster resolves to itself, is not a player, and so still flags
    // nobody.
    //
    // `!player.isInsideZone(PVP) && player != target`: an attacker inside an
    // arena (or a running siege's field) neither flags nor stances, even
    // against someone standing outside it.
    let actor = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    if world.objects.has_component::<crate::model::Player>(&actor)
        && actor != target_oid
        && !crate::game_loop::combat::pvp::inside_pvp_zone(world, actor)
    {
        refresh_attack_stance(world, actor);
        crate::game_loop::combat::pvp::update_pvp_status_target(world, actor, target_oid);
    }
    // `Creature.doAutoAttack`'s fake-player arm: a fake player striking a
    // playable or another fake player goes in combat.
    crate::game_loop::npc::fake_player::flag_on_strike(world, attacker_oid, target_oid);
    // `Player.doAutoAttack`: a player striking a fake player is flagged.
    if world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid)
    {
        crate::game_loop::npc::fake_player::flag_striker(world, attacker_oid, target_oid);
    }
}

/// The polearm sweep's extra targets — Java's `ATTACK_COUNT_MAX` loop in
/// `generateAttackTargetData`.
///
/// Returns nothing at all unless the attacker's `ATTACK_COUNT_MAX` exceeds 1,
/// which on this dist means Polearm Mastery 216 (`HitNumber` 5). Candidates
/// must be alive, auto-attackable, inside the **weapon's** attack radius (66
/// for a polearm, 40 for most others) and within its attack angle of the
/// attacker's heading (120° for both — a weapon that declares no
/// `damage_range` falls back to angle 0, which selects nothing).
///
/// Java also skips the sweep when `PHYSICAL_POLEARM_TARGET_SINGLE > 0` — Focus
/// Attack (317), a toggle that trades the sweep for accuracy and crit damage.
/// Its two stat halves landed long before the sweep gate did, so until G34 S4
/// the toggle was a pure bonus with no cost.
/// The attacker's side of one swing, shared by every hit it rolls.
struct Swing<'a> {
    attacker_oid: i32,
    attacker: &'a super::Combatant,
    /// `getAttackType()` — the shield's ranged bonus.
    attack_type: crate::data::item_data::kinds::WeaponType,
    /// `getActiveWeaponItem()` is a bow or crossbow — the damage formula's
    /// 154 weapon mod.
    ranged_weapon: bool,
}

/// `generateHit` for one target: the miss roll, the soulshot (spent on the
/// swing's first hit that lands, its boost riding the rest), then the shield,
/// crit and damage of a hit that lands, halved for a dual hit. The shield
/// message goes out per hit. Returns (miss, crit, damage, blocked), where
/// `blocked` is `Hit`'s BLOCKED mask: a landed hit on a shield block or an
/// HP-blocked target.
fn roll_hit(
    world: &mut World,
    swing: &Swing,
    (target_oid, target): (i32, &super::Combatant),
    half_damage: bool,
    shot_consumed: &mut bool,
) -> (bool, bool, i32, bool) {
    let attacker = swing.attacker;
    let position = get_position(attacker.x, attacker.y, target.x, target.y, target.heading);
    let condition = world.data.hit_condition_bonus.condition_bonus(
        attacker.z,
        target.z,
        position,
        // `World::now_millis` rather than the free function: the night flag is
        // a decision the client can observe, and tests pin the clock with it.
        crate::model::game_time::is_night_at(world.now_millis()),
    );
    let miss_roll = world.roll(1000);
    let miss =
        formulas::physical::calc_hit_miss(attacker.accuracy, target.evasion, condition, miss_roll);
    if !*shot_consumed && !miss {
        *shot_consumed = if is_npc_oid(swing.attacker_oid) {
            crate::game_loop::servitor::uncharge_soulshot(world, swing.attacker_oid)
        } else {
            world
                .objects
                .get_component_mut::<crate::model::Player>(&swing.attacker_oid)
                .is_some_and(|p| p.uncharge_shot(crate::model::ShotType::Soulshots))
        };
    }
    if miss {
        super::send_shield_message(world, target_oid, formulas::physical::SHIELD_NONE);
        return (true, false, 0, false);
    }
    // `Stat.SHOTS_BONUS`: an enchanted weapon lifts the soulshot multiplier
    // above the flat 2 (`ShotsBonusFinalizer`).
    let shots_bonus = shots_bonus_of(world, swing.attacker_oid);
    let (crit, dmg, shield) = roll_landed_hit(
        world,
        (swing.attacker_oid, attacker),
        (target_oid, target),
        swing.attack_type,
        swing.ranged_weapon,
        position,
        *shot_consumed,
        shots_bonus,
    );
    super::send_shield_message(world, target_oid, shield);
    let dmg = if half_damage { dmg / 2.0 } else { dmg };
    let blocked = shield != formulas::physical::SHIELD_NONE
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid);
    (false, crit, dmg as i32, blocked)
}

/// `getActiveWeaponItem()`'s id (0 for null): a player's right hand, a pet's
/// own (`Pet.getActiveWeaponInstance`: the `PET_EQUIP` item worn in the
/// right or both hands, kept in the owner's `PetInventory`). An NPC and a
/// servitor hold none — `Npc`/`Summon.getActiveWeaponItem()` return null
/// whatever the template's `rhand` shows (round 27; the port answered the
/// template's `rhand`, so an NPC archer waited out a reload).
pub(crate) fn active_weapon_id(world: &World, oid: i32) -> i32 {
    if let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
    {
        return inv.paperdoll_item_id(PaperdollSlot::RHand);
    }
    if !world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&oid)
    {
        return 0;
    }
    crate::game_loop::servitor::owner_of(world, oid)
        .and_then(|owner| {
            world
                .objects
                .get_component::<crate::model::inventory::PetInventory>(&owner)
        })
        .map_or(0, |pi| pi.0.paperdoll_item_id(PaperdollSlot::RHand))
}

/// `doAutoAttack`'s refusals between the attack-disabled gate and
/// `stopEffectsOnAction`: an untargetable target; an NPC swinging at a
/// fake-dead one, a target outside the surrounding regions, a player swinging
/// at a dead one; a transform that cannot attack (`normal_attackable="0"`);
/// and for a player or a summon (`asPlayer()` is the owner) a siege ally and
/// a target now inside a peace zone, which also drop the attack, and an
/// event team-mate. True when the swing is refused.
fn refuses_swing(world: &mut World, attacker_oid: i32, target_oid: i32) -> bool {
    if !super::target::is_targetable(world, target_oid) {
        return true;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    let player = world
        .objects
        .has_component::<crate::model::Player>(&player)
        .then_some(player);
    let client = player.and_then(|p| helpers::client_for_player(world, p));
    // Java's `isNpc()`: not a summon or pet.
    let attacker_is_npc = world
        .objects
        .has_component::<crate::model::npc::Npc>(&attacker_oid)
        && !helpers::is_playable(world, attacker_oid);
    // `getAI().setIntention(ACTIVE)`: a player goes IDLE (its order, follow
    // and walk stop), an NPC's AI goes back to its scan. The summon AI
    // re-decides on its own beat, so only its order is dropped.
    let drop_attack = |world: &mut World| {
        if player == Some(attacker_oid) {
            super::set_player_idle_intention(world, attacker_oid);
        } else {
            world.objects.remove_component::<Intent>(&attacker_oid);
        }
        if attacker_is_npc {
            npc::ai::set_active_intention(world, attacker_oid);
        }
    };
    // `(isNpc() && target.isAlikeDead()) || !isInSurroundingRegion(target)
    // || (isPlayer() && target.isDead())`: intention ACTIVE and ActionFailed.
    // Round 23: only the first leg was ported.
    let surrounding = match (
        position::region_cell_of(world, attacker_oid),
        position::region_cell_of(world, target_oid),
    ) {
        (Some(a), Some(b)) => (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1,
        // A gate carries no region cell; it is reached by its own swing.
        _ => true,
    };
    let attacker_is_player = world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid);
    if (attacker_is_npc && helpers::is_alike_dead(world, target_oid))
        || !surrounding
        || (attacker_is_player && helpers::is_dead(world, target_oid))
    {
        drop_attack(world);
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    // `_transform != null && !_transform.canAttack()`, for any creature
    // (round 25: players only).
    let cannot_attack_form = world
        .data
        .transforms
        .get(crate::game_loop::admin::transforms::transform_id_of(
            world,
            attacker_oid,
        ))
        .is_some_and(|t| !t.can_attack);
    if cannot_attack_form {
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    let Some(player) = player else {
        return false;
    };
    if crate::game_loop::combat::pvp::is_siege_friend(world, player, target_oid) {
        if let Some(cid) = client {
            helpers::send_sm_and_action_failed(
                world,
                cid,
                sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
                &[],
            );
        }
        return true;
    }
    if crate::game_loop::space::zones::is_inside_peace_zone(world, attacker_oid, target_oid) {
        drop_attack(world);
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    // "Events": `player.isOnEvent() && !player.isOnSoloEvent() &&
    // target.isPlayable() && player.getTeam() == target.asPlayer().getTeam()`
    // refuses with ActionFailed and keeps the intention (round 23: missing).
    let team_of = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .map(|p| (p.on_event, p.on_solo_event, p.team))
    };
    if let Some((true, false, team)) = team_of(player)
        && helpers::is_playable(world, target_oid)
        && team_of(crate::game_loop::combat::pvp::acting_player(
            world, target_oid,
        ))
        .is_some_and(|(_, _, t)| t == team)
    {
        if let Some(cid) = client {
            helpers::send_action_failed(world, cid);
        }
        return true;
    }
    false
}

fn sweep_targets(world: &World, attacker_oid: i32, main_target: i32, weapon_id: i32) -> Vec<i32> {
    let max_targets = helpers::stat_add(
        world,
        attacker_oid,
        crate::model::stats::Stat::AttackCountMax,
    ) as i32
        + 1; // the base 1 target
    if max_targets <= 1 {
        return Vec::new();
    }
    // Focus Attack: give up the sweep entirely.
    if world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&attacker_oid)
        .map(|m| {
            crate::model::stat_finalize::finalize(
                m,
                crate::model::stats::Stat::PhysicalPolearmTargetSingle,
                0.0,
            )
        })
        .unwrap_or(0.0)
        > 0.0
    {
        return Vec::new();
    }
    let (radius, angle) = sweep_radius_angle(world, attacker_oid, weapon_id);
    if radius <= 0 || angle <= 0 {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, attacker_oid) else {
        return Vec::new();
    };
    let Some(region) = position::region_cell_of(world, attacker_oid) else {
        return Vec::new();
    };
    let heading_deg = origin.heading as f64 * 360.0 / 65536.0;
    let instance = helpers::instance_of(world, attacker_oid);

    // `getVisibleObjectsInRange(this, Creature.class, maxRadius)`: every
    // creature of the surrounding regions in the same instance, within the
    // radius in 3D — players and summons as well as NPCs (round 23; the port
    // took template-auto-attackable NPCs only). Doors are creatures too: a
    // gate the attacker may batter (`Door.isAutoAttackable`) is swept, and its
    // hit lands through `handle_attack_hit`'s door branch.
    let candidates: Vec<i32> = world
        .players_visible_from(region)
        .chain(world.npcs_visible_from(region))
        .chain(world.doors_visible_from(region))
        .collect();
    let mut out = Vec::new();
    let mut room = max_targets - 1; // the main target already used one
    for candidate in candidates {
        if room <= 0 {
            break;
        }
        if candidate == main_target || candidate == attacker_oid {
            continue;
        }
        if helpers::instance_of(world, candidate) != instance {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        let (dx, dy, dz) = (
            (pos.x - origin.x) as f64,
            (pos.y - origin.y) as f64,
            (pos.z - origin.z) as f64,
        );
        if (dx * dx + dy * dy + dz * dz).sqrt() > radius as f64 {
            continue;
        }
        // `obj.isAlikeDead()`: dead or playing dead; a door is dead once
        // breached.
        let dead = match world
            .objects
            .get_component::<crate::model::door::Door>(&candidate)
        {
            Some(door) => door.current_hp <= 0,
            None => {
                vitals_of(world, candidate).is_none() || helpers::is_alike_dead(world, candidate)
            }
        };
        if dead {
            continue;
        }
        // `obj.isAutoAttackable(this)`, the same gate a click goes through.
        if !super::target::is_auto_attackable(world, attacker_oid, candidate) {
            continue;
        }
        // `Math.abs(calculateDirectionTo(obj) - headingAngle) > angle` → skip.
        // J, fixed: Java does not wrap the difference, so near heading 0°/360°
        // a target just across the seam (heading 350°, direction 10°: 340°
        // apart) is skipped though it stands 20° off. The port takes the
        // short way round, the cone the angle means.
        let direction = dy.atan2(dx).to_degrees();
        let mut delta = (direction - heading_deg).abs() % 360.0;
        if delta > 180.0 {
            delta = 360.0 - delta;
        }
        if delta > angle as f64 {
            continue;
        }
        out.push(candidate);
        room -= 1;
    }
    out
}

/// `getStat().getPhysicalAttackRadius()` / `getPhysicalAttackAngle()`: a
/// playable reads its active weapon's `damage_range` (a servitor has no
/// weapon item, nor does a pet with nothing worn: 40 and 0); a bare-handed player's active weapon is its fist template
/// (`findFistsWeaponItem`, `damage_range` `0;0;40;120`), so it sweeps over 40
/// and 120 (round 25; the port read 40 and 0). Any other NPC swings over 40
/// and its template's `<attack width>` (`NpcStat`; Java's default 120).
/// Round 23: NPC attackers never swept.
fn sweep_radius_angle(world: &World, attacker_oid: i32, weapon_id: i32) -> (i32, i32) {
    if helpers::is_playable(world, attacker_oid) {
        let weapon_id = match world
            .objects
            .get_component::<crate::model::Player>(&attacker_oid)
        {
            Some(p) if weapon_id == 0 => p.fists_item_id(),
            _ => weapon_id,
        };
        // `PlayableStat`: the weapon's radius and angle — a pet's own weapon
        // too — else `CreatureStat`'s 40 and 0.
        if let Some(t) = world.data.item_data.get(weapon_id) {
            return (t.attack_radius, t.attack_angle);
        }
        return (40, 0);
    }
    let angle = npc::npc_template(world, attacker_oid).map_or(0, |t| t.base_attack_angle);
    (40, angle)
}

/// `ScheduledTask::AttackHit` — `onHitTimeNotDual` + `onHitTarget`: the swing
/// lands (or misses).
/// Java `Creature.abortAttack()` — the swing already in flight never lands.
///
/// Java cancels the scheduled hit through its task handle. The port's
/// scheduler cannot cancel, so this bumps the attacker's swing counter and the
/// stale hit is dropped when it fires (see `AttackState::swing_seq`). The
/// observable behaviour is the same: no damage, no hit packet, no aggro.
///
/// A creature with no `AttackState` has never swung, so there is nothing to
/// abort — the miss is not silent, it is vacuous.
///
/// Java does it only `if (isAttackingNow())`, and then also sends the
/// attacker `ActionFailed`, so the client stops the swing animation.
pub(crate) fn abort_attack(world: &mut World, object_id: i32) {
    let now = world.tick;
    let Some(st) = world.objects.get_component_mut::<AttackState>(&object_id) else {
        return;
    };
    if st.attack_end_tick <= now {
        return;
    }
    st.swing_seq = st.swing_seq.wrapping_add(1);
    st.finish_cancelled = true;
    if let Some(cid) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, cid);
    }
}

pub(crate) fn handle_attack_hit(
    world: &mut World,
    attacker: i32,
    target: i32,
    damage: i32,
    miss: bool,
    crit: bool,
    swing_seq: u64,
) {
    // Java `abortAttack()` cancels the scheduled hit; the port drops it here
    // instead, because a heap-backed scheduler has no cancel handle. A stale
    // seq means the swing was aborted after this hit was queued — by a stun,
    // a paralyze, or anything else that calls `abort_attack`.
    if world
        .objects
        .get_component::<AttackState>(&attacker)
        .is_some_and(|st| st.swing_seq != swing_seq)
    {
        return;
    }
    // Attacker died mid-swing → EVT_CANCEL (nothing lands).
    let attacker_alive = vitals_of(world, attacker).map(|v| !v.dead);
    if attacker_alive != Some(true) {
        return;
    }
    // `Creature.onAttackFinish`: "Recharge any active auto-soulshot tasks for
    // current creature after the attack has successfully hit" — any hit of
    // the swing that did not miss, whatever became of its target since. Run
    // here, off the swing's own hit (a later one finds the charge already
    // there), so a skill used right after the swing starts charged.
    if !miss {
        if is_npc_oid(attacker) {
            crate::game_loop::servitor::recharge_shots(world, attacker, true);
        } else {
            crate::game_loop::items::recharge_shots(world, attacker, true, false, false);
        }
    }
    // A siege-gate swing (`do_door_swing`): doors have no `Vitals`, so they
    // take their own branch — re-checking the siege gate, since the hit can
    // outlive the siege ending mid-swing. `onFirstHitTimeUp`'s
    // `target.isDead()` drops a hit on a gate broken since the swing began
    // (round 51: the port sent the damage message and called the guards).
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target)
    {
        if !super::target_is_dead(world, target)
            && crate::game_loop::siege::attackable_door(world, attacker, target)
        {
            apply_door_damage(
                world,
                attacker,
                target,
                damage,
                super::DamageHit {
                    critical: crit,
                    ..Default::default()
                },
            );
        }
        return;
    }
    // Target dead/gone → skipped (Java's per-hit target check).
    let target_alive = vitals_of(world, target).map(|v| !v.dead);
    if target_alive != Some(true) {
        return;
    }

    if miss {
        // `notifyAttackAvoid` — no message: Salvation's callers never pass
        // `sendDamageMessage` a miss. Nor a combat stance for the target:
        // that comes only from `doAttack` on a landed hit.
        crate::game_loop::skills::effects::fire_avoid_triggers(world, attacker, target);
        return;
    }
    if arrow_blocked(world, attacker, target) {
        return;
    }

    // The auto-attack path is `doAttack` proper: vampiric absorb + reflect ride
    // along (`skill_magic = None` — there is no skill).
    let damage = super::do_attack_multipliers(world, attacker, target, damage as f64, false);
    apply_attack_damage(world, attacker, target, damage, false, crit, None, 0);
    // `ON_CREATURE_ATTACK`: the attacker's Incarnations take up its target.
    crate::game_loop::npc::doppelganger::on_summoner_offense(world, attacker, target);

    // The augment-option procs ride the same event (Java runs both loops in
    // `onHitTarget`): `ATTACK` on a normal hit, `CRITICAL` on a crit.
    crate::game_loop::skills::effects::fire_option_attack_triggers(world, attacker, target, crit);
    // Then the weapon's own `ON_CRITICAL_SKILL` procs on a crit.
    if crit {
        crate::game_loop::items::item_skills::apply_conditional_skills(
            world,
            attacker,
            target,
            None,
            crate::data::item_data::template::ItemSkillType::OnCriticalSkill,
        );
    }
    wipe_cp_on_cursed_hit(world, attacker, target);
}

/// `onHitTarget`'s tail: "If hit by a cursed weapon, CP is reduced to 0. If a
/// cursed weapon is hit by a Hero, CP is reduced to 0." — unless the target
/// is HP-blocked. `setCurrentCp(0)` sends the StatusUpdate (self and party).
fn wipe_cp_on_cursed_hit(world: &mut World, attacker: i32, target: i32) {
    let cursed = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    };
    let Some(hero) = world
        .objects
        .get_component::<crate::model::Player>(&attacker)
        .map(|p| p.is_hero)
    else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
        || !(cursed(world, attacker) || (hero && cursed(world, target)))
    {
        return;
    }
    let Some(pv) = world
        .objects
        .get_component_mut::<crate::model::components::stats::PlayerVitals>(&target)
    else {
        return;
    };
    pv.cur_cp = 0.0;
    helpers::send_to_player(
        world,
        target,
        server_packets::status_update(
            target,
            true,
            0,
            &[(server_packets::status_update_type::CUR_CP, 0)],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, target);
}

/// `onHitTimeNotDual`: "Avoid arrows dealing damage when the target hides
/// behind something" — a bow or crossbow hit whose target is out of sight
/// when it lands does nothing; the target is told it avoided the attack and
/// the shooter that it missed. True when the arrow is stopped.
fn arrow_blocked(world: &World, attacker: i32, target: i32) -> bool {
    let weapon_id = active_weapon_id(world, attacker);
    if weapon_id == 0 || !super::ranged::is_ranged(world.data.item_data.weapon_type(weapon_id)) {
        return false;
    }
    let (Some(a), Some(t)) = (
        maybe_position(world, attacker),
        maybe_position(world, target),
    ) else {
        return false;
    };
    if crate::game_loop::space::position::can_see_object(world, attacker, &a, target, &t) {
        return false;
    }
    helpers::send_sm_to_player(
        world,
        target,
        sm_ids::YOU_HAVE_AVOIDED_C1_S_ATTACK,
        &[SmParam::Text(helpers::object_name(world, attacker))],
    );
    helpers::send_sm_bare_to_player(world, attacker, sm_ids::YOU_HAVE_MISSED);
    true
}

/// How an attacker shows up in the *victim's* damage messages ($c2).
pub(crate) fn attacker_display_name(world: &World, attacker: i32) -> SmParam {
    if let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&attacker)
    {
        SmParam::PlayerName(p.shown_name().to_string())
    } else if let Some(t) = npc::npc_template(world, attacker) {
        SmParam::NpcName(t.id)
    } else {
        SmParam::Text(String::new())
    }
}

/// `generateHit` past the miss roll: the shield, the crit and the damage of a
/// hit that landed, rolled off `world`'s stream. No side effects beyond the
/// rolls — the soulshot is spent and the block announced by the caller.
pub(crate) fn roll_landed_hit(
    world: &mut World,
    (attacker_oid, attacker): (i32, &super::Combatant),
    (target_oid, target): (i32, &super::Combatant),
    attack_type: crate::data::item_data::kinds::WeaponType,
    ranged_weapon: bool,
    position: crate::model::movement::Position,
    ss: bool,
    shots_bonus: f64,
) -> (bool, f64, u8) {
    // Shield block (`calcShldUse`): the same 120° front arc and roll shape
    // as a skill's (round 23; the swing used the FRONT/SIDE/BACK bands, so a
    // side swing could be blocked), and a **bow** attacker raises the block
    // rate by 30 % (`attacker.getAttackType().isRanged()`).
    let shield = super::roll_block(
        world,
        (attacker_oid, target_oid),
        target.holds_shield,
        target.shield_rate,
        target.con_bonus,
        super::ranged::is_ranged(attack_type),
    );
    let crit_roll = world.roll(1000);
    // `DEFENCE_CRITICAL_RATE`/`_ADD` are read off the **defender** — Light
    // Armor Mastery 233 makes its wearer harder to crit, it does not make
    // its wearer crit less.
    let (def_crit_rate, def_crit_add) = defence_crit_rate(world, target_oid);
    let crit = formulas::physical::calc_auto_attack_crit(
        attacker.crit_stat,
        def_crit_rate,
        def_crit_add,
        position,
        crit_rate_position_mul(world, attacker_oid, position),
        attacker.z,
        target.z,
        // `calcCrit`'s level term fires when either side is 78+.
        crate::game_loop::skills::effects::creature_level(world, attacker_oid),
        crate::game_loop::skills::effects::creature_level(world, target_oid),
        world.data.combat_caps.max_p_crit_rate,
        crit_roll,
    );
    let r = attacker.random_dmg;
    let rand_roll = if r > 0 { world.roll(2 * r + 1) - r } else { 0 };
    // A normal block adds the shield's defence to pDef; a perfect block
    // reduces the hit to 1 (Java `SHIELD_DEFENSE_PERFECT_BLOCK`).
    let eff_pdef = target.p_def
        + if shield == formulas::physical::SHIELD_SUCCEED {
            target.shield_def
        } else {
            0.0
        };
    let dmg = if shield == formulas::physical::SHIELD_PERFECT {
        1.0
    } else {
        // `calcAutoAttackDamage`'s own `damage *= calcAttackTraitBonus(...)`
        // — the weapon trait plus every group-2 weakness, which is what
        // makes the Hunter's "Detect … Weakness" line pay off.
        formulas::physical::calc_auto_attack_damage(
            attacker.p_atk,
            formulas::physical::random_damage_multiplier(rand_roll),
            position,
            eff_pdef,
            crit,
            crit_damage_auto(world, attacker_oid, target_oid, position),
            ss,
            shots_bonus,
            // A bow/crossbow (`getActiveWeaponItem()`) swings on Java's
            // **154** weapon mod, and its crits split across both halves of
            // the expression.
            ranged_weapon,
            // `calcAutoAttackDamage`'s own `damage *= calcAttackTraitBonus(...)`
            // — the weapon trait plus every group-2 weakness, which is what
            // makes the Hunter's "Detect … Weakness" line pay off.
            crate::game_loop::skills::effects::calc_attack_trait_bonus(
                world,
                attacker_oid,
                target_oid,
            ),
            // `calcAttributeBonus(attacker, target, **null**)`: with no
            // skill to name an element the attacker's strongest POWER
            // stat elects one, so an elemental weapon buff reaches
            // plain swings too.
            crate::game_loop::skills::effects::attribute_mod_no_skill(
                world,
                attacker_oid,
                target_oid,
            ),
            // `calcAutoAttackDamage`'s own `pvpPveMod`, passed a **null
            // skill** — so an auto-attack reads the PHYSICAL_ATTACK pair,
            // never either skill pair.
            crate::game_loop::skills::effects::pvp_pve_bonus(world, attacker_oid, target_oid, None),
            helpers::stat_mul(
                world,
                attacker_oid,
                crate::model::stats::Stat::AutoAttackDamageBonus,
            ),
        )
    };
    (crit, dmg, shield)
}
