//! A player taking damage (`Player.reduceCurrentHp`): the servitor and
//! player damage transfers, Arcane Shield's mana shield, then CP and HP.

use super::{DamageHit, apply_physical_damage, gm_cannot_give_damage};
use crate::game_loop::combat::attacker_display_name;
use crate::game_loop::combat::is_npc_oid;
use crate::game_loop::combat::refresh_attack_stance;
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::stats::PlayerVitals;
use data::model::components::stats::Vitals;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// `PlayerStatus.reduceHp` for a physical hit: CP absorbs first only against
/// playable attackers (mobs bite straight into HP), casts can break
/// (`Formulas.calcAtkBreak`), 0 HP → `doDie`.
/// `PlayerStatus.reduceHp`'s `TRANSFER_DAMAGE_SUMMON_PERCENT` block — returns
/// the damage left for the owner after the servitor's share, and the share.
///
/// Java's three guards all matter: there must *be* a first servitor, it must be
/// within 1000 units, and the transfer is clamped to `currentHp - 1` so Transfer
/// Pain can never kill the pet it is protecting you with.
fn transfer_damage_to_servitor(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) -> (f64, i32) {
    let percent = helpers::stat_add(
        world,
        player_oid,
        data::model::stats::Stat::TransferDamageSummonPercent,
    );
    if percent <= 0.0 {
        return (damage, 0);
    }
    let Some(servitor) = crate::game_loop::servitor::first_servitor(world, player_oid) else {
        return (damage, 0);
    };
    if !crate::game_loop::space::distance::within_3d(world, player_oid, servitor, 1000.0) {
        return (damage, 0);
    }
    // `((int) amount * (int) percent) / 100`: integer maths throughout, the
    // division included, and the cap is `(int) summon.getCurrentHp() - 1`.
    let servitor_hp = world
        .objects
        .get_component::<Vitals>(&servitor)
        .map_or(0, |v| v.cur_hp as i32);
    let transferred = (((damage as i32) * (percent as i32)) / 100).min(servitor_hp - 1);
    if transferred <= 0 {
        return (damage, 0);
    }
    let moved = transferred;
    let transferred = f64::from(transferred);
    // `summon.reduceCurrentHp(transferDmg, attacker, null)`.
    apply_physical_damage(
        world,
        attacker_oid,
        servitor,
        transferred,
        DamageHit {
            overload: true,
            ..DamageHit::default()
        },
    );
    (damage - transferred, moved)
}

/// Arcane Shield 1556's skill id, the buff `PlayerStatus.reduceHp` stops
/// when the shield drains the last MP.
const ARCANE_SHIELD: i32 = 1556;

/// `PlayerStatus.reduceHp`'s `MANA_SHIELD_PERCENT` block. `None` means MP
/// paid for the whole hit and `reduceHp` returns; otherwise the damage
/// left for the CP/HP pools.
///
/// Parity note: Java computes the shield's share and then charges MP
/// `amount - share`, the *rest* of the hit, so a 60 % shield spends MP on
/// 40 % of the damage and the player's HP takes none of it.
fn mana_shield(world: &mut World, player_oid: i32, damage: f64) -> Option<f64> {
    let percent = helpers::stat_value(
        world,
        player_oid,
        data::model::stats::Stat::ManaShieldPercent,
        0.0,
    );
    let share = (damage as i32).wrapping_mul(percent as i32) / 100;
    if share <= 0 {
        return Some(damage);
    }
    let mp_damage = (damage - f64::from(share)).trunc();
    let cur_mp = world
        .objects
        .get_component::<Vitals>(&player_oid)
        .map_or(0.0, |v| v.cur_mp);
    if mp_damage > cur_mp {
        helpers::send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::MP_BECAME_0_AND_THE_ARCANE_SHIELD_IS_DISAPPEARING,
        );
        crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, ARCANE_SHIELD);
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
            v.cur_mp = 0.0;
        }
        crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
        return Some(mp_damage - cur_mp);
    }
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&player_oid) {
        v.cur_mp -= mp_damage;
    }
    crate::game_loop::skills::effects::broadcast_vitals(world, player_oid);
    helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::ARCANE_SHIELD_DECREASED_YOUR_MP_BY_S1_INSTEAD_OF_HP,
        &[SmParam::Int(mp_damage as i32)],
    );
    None
}

/// `PlayerStatus.reduceHp`'s and `SummonStatus.reduceHp`'s
/// `getTransferingDamageTo()` block (Shelter 47310, Shield of Faith 528):
/// returns the damage left for `victim` after the share sent to the buff's
/// caster.
///
/// The caster must be alive within 1000 (3D). For a player victim it must be
/// a party mate; for a summon, a member of its owner's party — or, when the
/// owner has no party, the owner itself. The share is capped at the caster's
/// `currentHp - 1`, and CP pays first against a playable attacker. In a party
/// the HP rest is split by the caster's party mates within 1000 (2D), and
/// the victim's damage drops only when someone is in range; the owner of a
/// partyless summon takes the whole rest.
///
/// F26: Salvation takes CP and then the **whole** share again off HP, and
/// through `reduceCurrentHp`, whose damage-taken modifiers push the capped
/// share past the cap. The port charges HP only the part CP did not pay,
/// straight to the pool, as the Essence handler does.
pub(super) fn transfer_damage_to_player(
    world: &mut World,
    victim: i32,
    attacker_oid: i32,
    damage: f64,
) -> f64 {
    use crate::game_loop::space::distance::{distance_2d, within_3d_collision};
    let Some(caster) = world
        .objects
        .get_component::<data::model::components::combat::TransferDamageTo>(&victim)
        .map(|t| t.0)
    else {
        return damage;
    };
    // The summon's owner stands in for it in the party tests.
    let owner = crate::game_loop::servitor::owner_of(world, victim);
    let anchor = owner.unwrap_or(victim);
    let in_party = crate::game_loop::party::party_members(world, anchor).is_some();
    let linked = if in_party {
        caster != victim && crate::game_loop::party::same_party(world, anchor, caster)
    } else {
        owner == Some(caster)
    };
    if !linked
        || helpers::is_dead(world, caster)
        || !within_3d_collision(world, victim, caster, 1000.0)
    {
        return damage;
    }
    // A summon keeps no `StatModifiers`: its Shield of Faith is read off its
    // buffs.
    let stat = data::model::stats::Stat::TransferDamageToPlayer;
    let percent = if world
        .objects
        .has_component::<data::model::components::stats::StatModifiers>(&victim)
    {
        helpers::stat_value(world, victim, stat, 0.0)
    } else {
        // `base * mul + add` on a 0 base.
        crate::game_loop::skills::effects::damage::npc_buff_stat(world, victim, stat).0
    };
    let caster_hp = world
        .objects
        .get_component::<Vitals>(&caster)
        .map_or(0.0, |v| v.cur_hp);
    let transfer = ((damage as i32).wrapping_mul(percent as i32) / 100).min(caster_hp as i32 - 1);
    if transfer <= 0 {
        return damage;
    }
    let radius = |oid: i32| {
        world
            .objects
            .get_component::<data::model::components::space::Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    let members_in_range = crate::game_loop::party::party_members(world, caster)
        .unwrap_or_default()
        .into_iter()
        .filter(|&m| m != caster)
        .filter(|&m| {
            distance_2d(world, m, caster).is_some_and(|d| d <= 1000.0 + radius(m) + radius(caster))
        })
        .count() as i32;
    let mut hp_damage = transfer;
    // `(attacker.isPlayable() || attacker.isFakePlayer()) && caster.getCurrentCp() > 0`.
    if (helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid))
        && let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&caster)
        && pv.cur_cp > 0.0
    {
        let cp = pv.cur_cp.min(f64::from(transfer));
        pv.cur_cp -= cp;
        hp_damage -= cp as i32;
        crate::game_loop::skills::effects::broadcast_vitals(world, caster);
    }
    let share = if !in_party {
        hp_damage
    } else if members_in_range > 0 {
        hp_damage / members_in_range
    } else {
        return damage;
    };
    player_receive_damage_ex(
        world,
        caster,
        attacker_oid,
        f64::from(share),
        DamageHit {
            direct_to_hp: true,
            ..DamageHit::default()
        },
    );
    damage - f64::from(transfer)
}

/// [`player_receive_damage_ex`] for a plain hit — the tests' shorthand
/// (`apply_physical_damage` passes the hit's own flags).
#[cfg(test)]
pub(crate) fn player_receive_damage(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
) {
    player_receive_damage_ex(
        world,
        player_oid,
        attacker_oid,
        damage,
        DamageHit::default(),
    )
}

/// A player's `PlayerStatus.reduceHp`. `hit` carries Java's `isDOT` (a DoT
/// tick sends no damage line) and `directlyToHp` — `reduceCurrentHp`'s fifth
/// argument, which `PlayerStatus.reduceHp` reads as "skip the CP pool
/// entirely". Environmental damage (drowning, falling) and Backstab (through
/// [`DamageHit::direct_to_hp`]) set it.
pub(crate) fn player_receive_damage_ex(
    world: &mut World,
    player_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) {
    let undying = crate::game_loop::combat::damage_message::is_undying(world, player_oid);
    let can_cheat_death =
        !undying && crate::game_loop::skills::effects::can_cheat_death(world, player_oid);
    // `PlayerStatus.reduceHp`'s `OFFLINE_MODE_NO_DAMAGE` gate: an unattended
    // shop cannot be hurt at all. Java's condition also re-checks the store
    // type, which is what `is_damage_immune` folds in.
    if crate::game_loop::commerce::offline_trade::is_damage_immune(world, player_oid) {
        return;
    }
    // `if (player.isAffected(DUELIST_FURY) && !attacker.isAffected(FACEOFF))
    // return;` — DoTs and HP consumption included, as Java has it.
    if crate::game_loop::skills::abnormal::fury_unfaced(world, player_oid, attacker_oid) {
        return;
    }
    // `PlayerStatus.reduceHp`: `if (!isHPConsumption) { if (awake)
    // stopEffectsOnDamage(); … }` — being hit strips every `<removedOnDamage>`
    // buff, which is what wakes a slept player and un-hides a hidden one.
    //
    // Note this is *not* gated on `isDOT` the way the NPC twin in
    // `apply_physical_damage` is: Java puts the player's `stopEffectsOnDamage`
    // above the `if (!isDOT)` block that guards the stun/real-target breaks, so
    // a poison tick wakes a sleeping player even though it would not wake a
    // sleeping mob. Sits above the stand-up below because Java runs it first.
    crate::game_loop::skills::effects::stop_effects_on_damage(world, player_oid);
    // `PlayerStatus.reduceHp`: being hit stands a seated victim up — and a
    // crafter/shopkeeper loses their store with it. This is why you cannot
    // sit-tank.
    if world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(|p| p.store_type != 0)
    {
        crate::game_loop::commerce::private_store::quit_store(world, player_oid);
    } else if crate::game_loop::character::sit_stand::is_sitting(world, player_oid) {
        crate::game_loop::character::sit_stand::stand_up(world, player_oid);
    }
    // `PlayerStatus.reduceHp`: a GM whose access level gives no damage deals
    // none — checked after the effects and the stand-up, as Java does.
    if attacker_oid != player_oid && gm_cannot_give_damage(world, attacker_oid) {
        return;
    }
    // The duel block beside it, for a player attacker (`attacker.asPlayer()`):
    // a duellist knocked out or already the winner takes nothing, and a
    // stranger's hit interrupts the duel.
    if attacker_oid != player_oid
        && world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
        && crate::game_loop::combat::duel::player_hit_blocked(world, player_oid, attacker_oid)
    {
        return;
    }
    // `attacker.isPlayable() || attacker.isFakePlayer()`: a summon's blow
    // meets CP like its owner's, and so does a fake player's.
    let attacker_is_playable = helpers::is_playable(world, attacker_oid)
        || crate::game_loop::npc::fake_player::is_fake(world, attacker_oid);
    // `PlayerStatus.reduceHp` wraps its whole attacker-aware block — the CP
    // absorb *and* the `C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2` line — in
    // `if ((attacker != null) && (attacker != getActiveChar()))`. Damage you
    // deal to yourself is silent and bypasses CP.
    //
    // This is not a corner case: the environmental-damage paths all name the
    // victim as their own attacker (Java's `WaterTask` passes `_player`), so
    // without the guard drowning printed "Bob has received 4 damage from Bob"
    // next to its own "unable to breathe" line, and lava let CP soak the tick.
    let attacker_is_other = attacker_oid != player_oid;
    // Invulnerability is the caller's `isHpBlocked` gate, which a DoT tick
    // passes: Java's `PlayerStatus.reduceHp` has no other.
    // `PlayerStatus.reduceHp`'s transfer block (Transfer Pain 1262), ahead of
    // the CP pool exactly as Java has it: a share of the incoming damage is
    // redirected to the first servitor **within 1000 units**, capped so it can
    // never kill it (`min(summon.getCurrentHp() - 1, tDmg)`), and the
    // player's damage is reduced by whatever actually landed there.
    //
    // It sits inside the `attacker != null && attacker != player` block too:
    // a fall or a drowning tick moves nothing to the servitor.
    let (mut damage, to_servitor) = if attacker_is_other {
        transfer_damage_to_servitor(world, player_oid, attacker_oid, damage)
    } else {
        (damage, 0)
    };
    // Java's `fullValue`, the figure the damage message reports: the
    // transfers lower it, the mana shield does not.
    let mut full_value = damage;
    // The mana shield and the player transfer sit inside the same
    // `attacker != null && attacker != player` block as the CP absorb.
    if attacker_is_other {
        let Some(left) = mana_shield(world, player_oid, damage) else {
            return;
        };
        let after = transfer_damage_to_player(world, player_oid, attacker_oid, left);
        if after != left {
            full_value = after;
        }
        damage = after;
    }
    let mut died = false;
    let mut cheated_death = false;
    let (remaining, cur_hp) = {
        let Some((vitals, mut pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &mut PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        let mut remaining = damage;
        if attacker_is_other && attacker_is_playable && !hit.direct_to_hp {
            let cp_absorb = remaining.min(pvitals.cur_cp);
            pvitals.cur_cp -= cp_absorb;
            remaining -= cp_absorb;
        }
        (remaining, vitals.cur_hp)
    };
    // `newHp <= 0`: a listener's cheat death first, then a live duel's
    // defeat — HP stays at 1 and the duel learns who fell. Whatever landed
    // the blow, a player, a summon or a monster.
    let lethal = remaining > 0.0 && !undying && cur_hp - remaining <= 0.0;
    let duel_defeat = lethal
        && !can_cheat_death
        && crate::game_loop::combat::duel::duel_lethal_guard(world, player_oid, remaining);
    // The duel defeat's `attacker.getAI().setIntention(ACTIVE)` and the
    // attacker's `ActionFailed`.
    if duel_defeat && attacker_oid != player_oid {
        if world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
        {
            // A player's ACTIVE is `setIntention(IDLE)`: the walk stops
            // whatever the intention was.
            crate::game_loop::combat::set_player_idle_intention(world, attacker_oid);
            if let Some(cid) = helpers::client_for_player(world, attacker_oid) {
                helpers::send_action_failed(world, cid);
            }
        } else if is_npc_oid(attacker_oid) {
            npc::ai::set_active_intention(world, attacker_oid);
        }
    }
    let (cp_after, hp_after) = {
        let Some((mut vitals, pvitals)) = world
            .objects
            .get_many_mut::<(&mut Vitals, &PlayerVitals)>(&player_oid)
        else {
            return;
        };
        if duel_defeat {
            // Already at 1 HP.
        } else if lethal && can_cheat_death {
            // `ON_PLAYER_CHEAT_DEATH`: `reduceHp` returns with HP as it was.
            cheated_death = true;
        } else {
            let floor = if undying { 1.0 } else { 0.0 };
            vitals.cur_hp = (vitals.cur_hp - remaining).max(floor);
            if vitals.cur_hp < 0.5 {
                vitals.cur_hp = 0.0;
                died = true;
            }
        }
        (pvitals.cur_cp as i32, vitals.cur_hp as i32)
    };
    // Java notifies the listener async; it runs here, before the pools go
    // out below.
    let (cp_after, hp_after) = if cheated_death {
        crate::game_loop::skills::effects::cheat_death(world, player_oid);
        let cp = world
            .objects
            .get_component::<PlayerVitals>(&player_oid)
            .map_or(cp_after, |p| p.cur_cp as i32);
        let hp = world
            .objects
            .get_component::<Vitals>(&player_oid)
            .map_or(hp_after, |v| v.cur_hp as i32);
        (cp, hp)
    } else {
        (cp_after, hp_after)
    };

    // Dropping into an HP-conditioned passive's band turns it on — Java's
    // `ON_CREATURE_HP_CHANGE` listener forcing a stat recompute. This is the
    // *down* direction, and the one that has to be immediate: it is what makes
    // Final Frenzy pay off in the fight that triggered it.
    crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, player_oid);

    // Victim-side damage message + stance. Self-inflicted damage says nothing
    // (see `attacker_is_other`) — the environmental sources send their own
    // line instead, e.g. drowning's "you were unable to breathe".
    //
    // `if ((fullValue > 0) && !isDOT)`: a poison tick or a fully transferred
    // hit says nothing. The line carries the damage pop-up over the victim.
    let full_value = full_value as i32;
    let announce = attacker_is_other && full_value > 0 && !hit.dot;
    if let Some(client_id) = helpers::client_for_player(world, player_oid).filter(|_| announce) {
        let attacker_name = attacker_display_name(world, attacker_oid);
        let victim_name = helpers::shown_name_or_empty(world, player_oid);
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::C1_HAS_RECEIVED_S3_DAMAGE_FROM_C2,
                &[
                    SmParam::PlayerName(victim_name),
                    attacker_name,
                    SmParam::Int(full_value),
                    SmParam::Popup {
                        target: player_oid,
                        attacker: attacker_oid,
                        damage: -full_value,
                    },
                ],
            ),
        );
    }
    // Transfer Pain's share is reported to a player attacker beside it.
    if announce
        && to_servitor > 0
        && world
            .objects
            .has_component::<data::model::Player>(&attacker_oid)
    {
        helpers::send_sm_to_player(
            world,
            attacker_oid,
            sm_ids::YOU_HAVE_DEALT_S1_DAMAGE_TO_YOUR_TARGET_AND_S2_DAMAGE_TO_THE_SERVITOR,
            &[SmParam::Int(full_value), SmParam::Int(to_servitor)],
        );
    }
    if !died {
        refresh_attack_stance(world, player_oid);
    }

    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            true,
            0,
            &[
                (server_packets::status_update_type::CUR_CP, cp_after),
                (server_packets::status_update_type::CUR_HP, hp_after),
            ],
        ),
    );
    crate::game_loop::party::notify_party_vitals(world, player_oid);

    if died {
        crate::game_loop::death::player_do_die(world, player_oid, attacker_oid);
    }
    // The cast break is `doAttack`'s, not `reduceHp`'s: see [`attack_break`].
}
