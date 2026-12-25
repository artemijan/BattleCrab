use super::combatant;
use super::distance_2d;
use super::do_auto_attack;
use super::refresh_attack_stance;
use super::target;
use super::target_is_dead;
use super::wields_two_handed;
use super::{Combatant, stationary_pawn};
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::components;

use crate::game_loop::skills::effects::target_p_def;
use crate::game_loop::space::position;
use crate::model::PlayerIntent;

use crate::model::formulas;
use crate::model::movement;
use crate::model::movement::MoveData;
use crate::model::ticks::ms_to_ticks;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Port of `clientpackets/AttackRequest` + `Player.onActionRequest` →
/// `NpcAction`'s monster branch: clicking your already-selected monster
/// starts the attack loop. A click on something that isn't the current
/// target re-selects instead (Java falls back to `onAction`).
pub(crate) fn handle_attack_request(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::AttackRequest::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .has_component::<crate::model::Player>(&object_id)
    {
        return;
    }

    // "Avoid Attacks in Boat."
    if crate::game_loop::activities::fishing::in_boat(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THIS_IS_NOT_ALLOWED_WHILE_RIDING_A_FERRY_OR_BOAT,
            &[],
        );
        return;
    }
    // The bot-report penalty: a `BOT_PENALTY` buff whose `BlockAction` lists
    // -1 (`checkCondition(-1)`).
    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, -1) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        return;
    }
    // `if (target == null)`.
    if maybe_position(world, pkt.object_id).is_none() {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Java `AttackRequest`: `if ((!target.isTargetable() ||
    // player.isTargetingDisabled()) && !player.isGM())` — the force-attack
    // path has the same targeting gate as `Action`, GM exemption included.
    if (crate::game_loop::skills::abnormal::is_targeting_disabled(world, object_id)
        || !target::is_targetable(world, pkt.object_id))
        && !helpers::is_gm(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // "Players can't attack objects in the other instances", and "Only GMs
    // can directly attack invisible characters".
    if helpers::instance_of(world, pkt.object_id) != helpers::instance_of(world, object_id)
        || (world
            .objects
            .has_component::<crate::model::Player>(&pkt.object_id)
            && crate::game_loop::space::visibility::char_info_sight(
                world,
                pkt.object_id,
                object_id,
            )
            .is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `player.onActionRequest()`, after the gates above.
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    // `if (player.getTarget() != target) target.onAction(player)`: a request
    // on an unselected object only does what a plain click does (select it);
    // the next request, on the now-selected target, is the forced attack.
    // A ground item the player holds through `ItemTargetRef` counts as its
    // target too.
    if target::current(world, object_id) != Some(pkt.object_id)
        && !world
            .objects
            .get_component::<crate::model::components::combat::ItemTargetRef>(&object_id)
            .is_some_and(|t| t.0 == pkt.object_id)
    {
        target::on_action(world, client_id, object_id, pkt.object_id, false);
        return;
    }

    if helpers::is_dead(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `Creature.isAttackDisabled()` → `isDisabled()` → `hasBlockActions()`: a
    // stunned/asleep/paralyzed attacker is refused outright. Java's same
    // predicate also ORs `isPhysicalAttackMuted()` — the auto-attack lock,
    // distinct from `PHYSICAL_MUTED`'s skill lock (G34 S3). Java reaches these
    // inside the AI; the port refuses here.
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
        || crate::game_loop::skills::abnormal::is_physical_attack_muted(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `Creature.onForcedAttack`: nothing is force-attacked from a Block
    // Checker match.
    if crate::game_loop::events::block_checker::arena_of(world, object_id).is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `target != player && !isInStoreMode() && getActiveRequester() == null`
    // before `onForcedAttack`; anything else is an ActionFailed.
    if pkt.object_id == object_id
        || world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::character::requests::active_requester(world, object_id).is_some()
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `pkt.shift` is deliberately dropped — Java's `AttackRequest._attackId`
    // ("0 for simple click 1 for shift-click") is read and never used.
    attack_intent(world, client_id, object_id, pkt.object_id, true);
}

/// Shared entry for "the player wants to auto-attack this target" (from
/// `AttackRequest` or the second `Action` click): monsters, siege
/// towers/flags/guards and siege gates, plus flagged players. Clean players
/// need Ctrl (enforced client-side); plain folk only through the forced
/// `AttackRequest` path (`AltAttackableNpcs`). Out of reach the click starts a chase
/// (`player_attack_think` → `maybe_move_to_pawn`).
///
/// There is **no `dontMove` for melee**: `AttackRequest` reads the shift byte
/// into a field Java marks `@SuppressWarnings("unused")` and never looks at
/// again, so a shift-click walks the target down exactly like a plain one.
/// (`Action` case 1 doesn't reach here at all — it routes to `onActionShift`.)
/// The cast path's `dontMove` is real and lives in the target handlers.
pub(crate) fn start_attack_intent(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target_object_id: i32,
) {
    attack_intent(world, client_id, object_id, target_object_id, false);
}

/// [`start_attack_intent`] with `forced` set for `AttackRequest` — Java's
/// `onForcedAttack`, which (unlike the click path) lets a non-auto-attackable
/// NPC be engaged when it `canBeAttacked()` or the attacker's access level
/// has `allowPeaceAttack` (see [`target::npc_can_be_attacked`]). Also the
/// `Guard.onAction` click on a guard that hates the clicker, which Java hands
/// straight to `setIntention(ATTACK, …)`.
pub(crate) fn attack_intent(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target_object_id: i32,
    forced: bool,
) {
    // `Creature.doAttack`: `if (player.inObserverMode())` →
    // OBSERVERS_CANNOT_PARTICIPATE + ActionFailed. Asked before the approach
    // rather than at the swing: a spectator's camera has nothing to walk to.
    if crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::OBSERVERS_CANNOT_PARTICIPATE,
            &[],
        );
        return;
    }
    // `PlayableAI.onIntentionAttack`'s Blessing of Protection pair, then its
    // cursed-weapon pair (a wielder and anyone at level 20 or below cannot
    // touch each other): refused with INCORRECT_TARGET + ActionFailed for a
    // playable target.
    let target_is_playable = world
        .objects
        .has_component::<crate::model::Player>(&target_object_id)
        || world
            .objects
            .has_component::<components::summons::ServitorOf>(&target_object_id);
    if target_is_playable
        && (crate::game_loop::combat::pvp::protection_blessing_blocks(
            world,
            object_id,
            target_object_id,
        ) || crate::game_loop::combat::pvp::cursed_weapon_blocks(
            world,
            object_id,
            target_object_id,
            false,
        ))
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            &[],
        );
        return;
    }
    // `Creature.onForcedAttack`'s Olympiad block: the opponent, or what the
    // opponent summoned, once the battle is on.
    if target_is_playable && crate::game_loop::olympiad::in_match(world, object_id) {
        use crate::game_loop::olympiad::matches::{is_fighting, same_match};
        let owner = crate::game_loop::combat::pvp::acting_player(world, target_object_id);
        if crate::game_loop::olympiad::in_match(world, owner)
            && (!is_fighting(world, object_id) || !same_match(world, object_id, owner))
        {
            helpers::send_action_failed(world, client_id);
            return;
        }
    }
    let target_is_player = world
        .objects
        .has_component::<crate::model::Player>(&target_object_id);
    let target_dead = target_is_dead(world, target_object_id);
    if target_is_player {
        // `Creature.onForcedAttack` (the Ctrl/force melee path): the client only
        // sends an AttackRequest against a player when it means to — either
        // Ctrl-forced or a target it already knows is attackable (from our
        // RelationChanged). The server just refuses inside a peace zone; the
        // clean-player "needs Ctrl" gate is enforced client-side.
        if target_dead {
            helpers::send_action_failed(world, client_id);
            return;
        }
        if crate::game_loop::space::zones::is_inside_peace_zone(world, object_id, target_object_id)
        {
            if let Some(client_id) = helpers::client_for_player(world, object_id) {
                helpers::send_sm_and_action_failed(
                    world,
                    client_id,
                    sm_ids::YOU_MAY_NOT_ATTACK_THIS_TARGET_IN_A_PEACEFUL_ZONE,
                    &[],
                );
            }
            return;
        }
    } else {
        // NPCs: monsters (auto-attackable template) — plus siege towers/flags,
        // which combatants tear down during a siege, and the stationed guards,
        // which attackers (anyone but a defender) may attack. Anything else
        // needs a forced attack (Ctrl) and passes `Creature.onForcedAttack`'s
        // `!target.canBeAttacked() && !allowPeaceAttack` refusal.
        let attackable = target::is_auto_attackable(world, object_id, target_object_id)
            || (forced && forced_npc_attack_allowed(world, object_id, target_object_id));
        if !attackable || target_dead {
            helpers::send_action_failed(world, client_id);
            return;
        }
    }
    // `CreatureAI.onIntentionAttack`: a seated player (`Intention.REST`, which
    // `sitDown` sets) and a player whose skills are all disabled, who is
    // casting or whose control is blocked are refused with `ActionFailed`. A
    // click during a cast is not kept for later: `PlayerAI.changeIntention`
    // saves the running intention only when the new one is CAST.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Already attacking this very target: `clientActionFailed()` and nothing
    // else ("else client freezes until cancel target") — the running chase and
    // swing loop are left as they are.
    if world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .is_some_and(|i| {
            matches!(i.0, PlayerIntent::Attack { target_object_id: t } if t == target_object_id)
        })
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    stop_follow(world, object_id);
    // A new ATTACK intention thinks (`onIntentionAttack` → THINK), a held
    // non-attack-weapon refusal included.
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Attack { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    // Think immediately — first swing shouldn't wait for the next tick.
    player_attack_think(world, object_id);
}

/// `Creature.onForcedAttack`'s NPC gate: the target `canBeAttacked()`
/// (`AltAttackableNpcs` for plain folk), or the attacker's access level has
/// `allowPeaceAttack`. An `Artefact` overrides `onForcedAttack` to do nothing,
/// so it stays refused either way.
fn forced_npc_attack_allowed(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    if crate::game_loop::npc::npc_template(world, target_oid)
        .is_some_and(|t| t.type_name == "Artefact")
    {
        return false;
    }
    target::npc_can_be_attacked(world, target_oid)
        || world
            .objects
            .get_component::<crate::model::Player>(&attacker_oid)
            .is_some_and(|p| p.access_level_def(&world.data).allow_peace_attack)
}

/// `setIntention(AI_INTENTION_ATTACK, target)` from a *finished cast* — the
/// `nextAction` continuation. Distinct from [`start_attack_intent`], which is
/// the click path and re-runs the click-time gates (peace zone, the refusal
/// packets); by the time a cast has landed those have already been decided, so
/// this only sets the intent and thinks once.
pub(crate) fn resume_attack_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Attack { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    player_attack_think(world, object_id);
}

/// A player's melee swing against a targeted siege gate — the in-reach half of
/// the `DoorAction` attack path, called from `player_attack_think` once the
/// chase (`chase_target`) has closed the distance. Doors don't roll
/// miss/crit/shield and have no AI, so this is a straight pAtk-vs-pDef hit
/// (front, no shot); paced by the attacker's swing period so the loop
/// auto-repeats until the gate breaches, and the damage lands at the swing's
/// `timeToHit` through the same queued-hit machinery as `do_auto_attack`
/// (so an abort mid-swing drops it).
fn do_door_swing(world: &mut World, attacker_oid: i32, door_oid: i32) {
    // Re-check the siege gate (the loop can outlive the siege ending).
    if !crate::game_loop::siege::attackable_door(world, attacker_oid, door_oid) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&attacker_oid);
        return;
    }
    let Some(attacker) = combatant(world, attacker_oid) else {
        return;
    };
    let Some(dpos) = maybe_position(world, door_oid) else {
        return;
    };

    // Damage: pAtk vs the door's pDef (front, no crit, no shot).
    let door_pdef = target_p_def(world, door_oid);
    let damage = formulas::physical::calc_auto_attack_damage(
        attacker.p_atk,
        1.0,
        movement::Position::Front,
        door_pdef,
        false,
        // A door swing never crits, so the crit stats are never read.
        formulas::physical::CritDamage::default(),
        false,
        // No shot is spent on a door, so `SHOTS_BONUS` never multiplies
        // anything — Java's `ssBonus` is a flat 1 on the `ss == false` arm.
        1.0,
        // Doors are hit with whatever is in hand; the weapon mod still
        // applies, so a bow batters a gate on 154 like it does anything else.
        super::ranged::is_ranged(
            super::ranged::equipped_weapon_type(world, attacker_oid).unwrap_or_default(),
        ),
        // A door is not a creature: it carries no traits, no elements and no
        // pvp/pve side, so all three multipliers are their identity.
        1.0,
        1.0,
        1.0,
        helpers::stat_mul(
            world,
            attacker_oid,
            crate::model::stats::Stat::AutoAttackDamageBonus,
        ),
    ) as i32;

    // Face the gate (Java `doAttack` `setHeading`).
    let heading =
        movement::calculate_heading((dpos.x - attacker.x) as f64, (dpos.y - attacker.y) as f64);
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&attacker_oid)
    {
        pos.heading = heading;
    }

    // Pace the loop: hold the next swing for the attacker's attack period and
    // fire the swing-end hook (queued action), exactly like `do_auto_attack`.
    let time_atk = formulas::timing::calculate_time_between_attacks(attacker.p_atk_spd);
    let now = world.tick;
    let mut swing_seq = 0;
    if let Some(st) = world
        .objects
        .get_component_mut::<components::combat::AttackState>(&attacker_oid)
    {
        st.attack_end_tick = now + ms_to_ticks(time_atk);
        st.finish_cancelled = false;
        swing_seq = st.swing_seq;
    }
    world.scheduler.schedule(
        now + ms_to_ticks(time_atk),
        ScheduledTask::AttackFinish {
            object_id: attacker_oid,
            swing_seq,
        },
    );
    // Land the damage at `timeToHit`, like a creature swing (Java `doAttack`
    // schedules `onHitTimeNotDual`); the shared `AttackHit` task carries the
    // door branch, and the seq guard drops it if the swing is aborted.
    let two_handed = wields_two_handed(world, attacker_oid);
    let time_to_hit = formulas::timing::calculate_time_to_hit(
        time_atk,
        super::ranged::attack_type(world, attacker_oid),
        two_handed,
        false,
    );
    world.scheduler.schedule(
        now + ms_to_ticks(time_to_hit),
        ScheduledTask::AttackHit {
            attacker: attacker_oid,
            target: door_oid,
            damage,
            miss: false,
            crit: false,
            swing_seq,
        },
    );

    // Broadcast the swing.
    let hit = server_packets::AttackHit {
        target_object_id: door_oid,
        damage,
        miss: false,
        crit: false,
        soulshot: false,
        ss_grade: 0,
        blocked: false,
    };
    // A door swing is a player's (`player_attack_think`): the brooch-jewel
    // substitute applies as on any other `Attack`.
    let soulshot_visual = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&attacker_oid)
        .map_or(0, crate::model::brooch_jewel::soulshot_visual_substitute);
    let pkt = server_packets::attack(
        attacker_oid,
        soulshot_visual,
        std::slice::from_ref(&hit),
        attacker.x,
        attacker.y,
        attacker.z,
        dpos.x,
        dpos.y,
        dpos.z,
    );
    broadcast::broadcast_including_self(world, attacker_oid, &pkt);
    refresh_attack_stance(world, attacker_oid);
}

/// Apply damage to a siege door's HP; `siege::damage_door` pushes the
/// refreshed door status to nearby clients and handles a breach.
/// Shared by the melee swing (`do_door_swing`) and offensive skills
/// (`skills::effects::apply_skill_damage`).
///
/// `Door.reduceCurrentHp` hands a non-wall door straight to
/// `Creature.reduceCurrentHp`, so a gate hit publishes the damage events like
/// any other.
pub(crate) fn apply_door_damage(
    world: &mut World,
    attacker_oid: i32,
    door_oid: i32,
    damage: i32,
    hit: super::DamageHit,
) {
    // `Creature.doAttack` / `SkillCaster`: `notifyAction(ATTACKED)` on the
    // door's `DoorAI` before the damage lands.
    crate::game_loop::siege::doors::call_defenders(world, door_oid, attacker_oid);
    // `Door.reduceCurrentHp`: a wall outside an instance takes damage only
    // from a siege weapon servitor (golem, cannon); every other hit is lost
    // before `Creature.reduceCurrentHp` (no events, no HP change, and no
    // damage message — `sendDamageMessage` is the last line of that method,
    // and no other attack path sends one; round 51). The wall flag was not
    // read, so players broke the castle walls by hand.
    if wall_refuses(world, attacker_oid, door_oid) {
        return;
    }
    // A door carries no buffs, so nothing overrides the amount.
    let _ = super::fire_damage_events(world, attacker_oid, door_oid, f64::from(damage), hit);
    // `DoorStatus` is `CreatureStatus`: a door under a GM's `//invul`
    // (`isHpBlocked`, DoT aside) and a GM whose access level gives no damage
    // cut nothing, but the damage message still goes out (round 51).
    let blocked = (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, door_oid))
        || super::damage::gm_cannot_give_damage(world, attacker_oid);
    // `Door.broadcastStatusUpdate` overrides the creature one: the HP goes out
    // in `damage_door`'s `StaticObjectInfo` + `DoorStatusUpdate`, and no plain
    // `StatusUpdate` follows.
    if !blocked {
        crate::game_loop::siege::damage_door(world, door_oid, damage);
    }
    super::send_damage_message(world, attacker_oid, door_oid, damage, hit);
}

/// Whether `Door.reduceCurrentHp`'s wall gate drops this hit: the door is a
/// wall (`isWall`), not in an instance, and the attacker is not a servitor of
/// the `SIEGE_WEAPON` race.
fn wall_refuses(world: &World, attacker_oid: i32, door_oid: i32) -> bool {
    let is_wall = world
        .objects
        .get_component::<crate::model::door::Door>(&door_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .is_some_and(|t| t.is_wall);
    if !is_wall || helpers::instance_of(world, door_oid) != 0 {
        return false;
    }
    let siege_weapon = world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&attacker_oid)
        && crate::game_loop::npc::npc_template(world, attacker_oid)
            .and_then(|t| t.race)
            .is_some_and(|r| r == crate::enums::Race::SiegeWeapon as i32);
    !siege_weapon
}

/// Per-tick player combat system: drive every attack/cast intent one step.
/// The sweep is presence-filtered — only intent-holders are visited.
pub(crate) fn player_combat_tick(world: &mut World) {
    // `AbstractAI.changeIntention` calls `stopFollow()` on every intention
    // switch, and `clientNotifyDead`/`onIntentionIdle` do the same. Rather than
    // chase every one of those call sites, the invariant is enforced here: a
    // follow latch only outlives the intent that started it by one tick.
    let mut orphaned: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &components::space::Following)>(|(p, _)| {
            orphaned.push(p.object_id)
        });
    for object_id in orphaned {
        if !world
            .objects
            .has_component::<components::combat::Intent>(&object_id)
        {
            stop_follow(world, object_id);
        }
    }

    let mut ids: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &components::combat::Intent)>(|(p, _)| {
            ids.push(p.object_id)
        });
    for object_id in ids {
        // A move clicked mid-swing (`saveNextIntention(MOVE_TO)`) left the
        // intention standing: nothing thinks about it until the swing ends,
        // and then `onActionReadyToAct` replays the move before the think, so
        // the attack's target dying with the swing does not drop it. The
        // `AttackFinish` task is that replay; this one, at the swing's end
        // tick only, keeps the order should the think run first. Stunned,
        // asleep or paralysed, the stun aborted the swing, so no
        // `READY_TO_ACT` comes; the move waits, and the stun's end
        // (`BlockActions.onExit` → ACTIVE) forgets it. A move saved outside a
        // swing (skill-disabled, or saved again after a cast) waits in
        // `_nextIntention` for the next `READY_TO_ACT` / `FINISH_CASTING`
        // while the intention thinks on: no replay here, which would answer
        // one more `ActionFailed` and drop it.
        if matches!(
            world
                .objects
                .get_component::<components::combat::QueuedAction>(&object_id),
            Some(components::combat::QueuedAction::Move { .. })
        ) && !world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
            && !helpers::is_dead(world, object_id)
        {
            let (swing_end, finish_cancelled) = world
                .objects
                .get_component::<components::combat::AttackState>(&object_id)
                .map_or((0, false), |st| (st.attack_end_tick, st.finish_cancelled));
            if swing_end > world.tick
                || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id)
            {
                continue;
            }
            // A swing aborted by anything else (a cast, an olympiad or duel
            // stop, a script's `abortAttack`) lost its `READY_TO_ACT` too: the
            // move stays saved for the next event and the intention thinks on.
            if swing_end == world.tick && !finish_cancelled {
                run_queued_action(world, object_id, false);
                if !world
                    .objects
                    .has_component::<components::combat::Intent>(&object_id)
                {
                    continue;
                }
            }
        }
        match world
            .objects
            .get_component::<components::combat::Intent>(&object_id)
            .copied()
        {
            Some(components::combat::Intent(PlayerIntent::Attack { .. })) => {
                player_attack_think(world, object_id)
            }
            Some(components::combat::Intent(PlayerIntent::Cast { .. })) => {
                player_cast_think(world, object_id)
            }
            Some(components::combat::Intent(PlayerIntent::Interact { .. })) => {
                player_interact_think(world, object_id)
            }
            Some(components::combat::Intent(PlayerIntent::PickUp { .. })) => {
                player_pickup_think(world, object_id)
            }
            Some(components::combat::Intent(PlayerIntent::Follow { .. })) => {
                player_follow_think(world, object_id)
            }
            None => {}
        }
    }
}

/// `PlayerAI.thinkAttack`: chase into reach, swing when ready. Runs every
/// tick per intent-holding player; [`maybe_move_to_pawn`] keeps a running
/// follow to Java's think moments, and re-pathing is throttled in
/// [`chase_pawn`].
fn player_attack_think(world: &mut World, object_id: i32) {
    let Some(player) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return;
    };
    let Some(components::combat::Intent(PlayerIntent::Attack { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };

    // A swing refused for a non-attack weapon: Java's AI waits for its next
    // event, which clears the marker.
    if world
        .objects
        .has_component::<components::combat::AttackDormant>(&object_id)
    {
        return;
    }
    let dead = helpers::is_dead(world, object_id);
    if dead
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return; // casting pauses the loop (Java: CAST intention), death ends it via do_die.
    }
    // Stunned, asleep or paralyzed: no think at all. Java's AI is event-driven
    // — `startParalyze` aborts the swing, so no attack-finish event comes to
    // think again, and `doAutoAttack` does not gate a playable
    // (`!isPlayable() && isAttackDisabled()`). The port thinks every tick, so
    // without this a player kept swinging through a stun (issue #65).
    // `BlockActions.onExit` then sets the intention to ACTIVE.
    if crate::game_loop::skills::abnormal::is_blocked_from_actions(world, object_id) {
        return;
    }
    // A target that left the world out of this player's view: Java's AI
    // still holds it, alive, at its last spot (`players_forget_object`).
    let gone = gone_target_spot(world, object_id, target_object_id);
    // Target gone or dead → Java `checkTargetLostOrDead` → `setIntention(ACTIVE)`,
    // IDLE for a player: the chase (follow and walk) stops too. A breached
    // siege gate counts as dead.
    if gone.is_none() && target_is_dead(world, target_object_id) {
        set_player_idle_intention(world, object_id);
        // "Notify the target": `setTarget(null)`.
        world
            .objects
            .remove_component::<components::combat::AiTarget>(&object_id);
        return;
    }
    // Mid-swing: wait for the attack period to pass (`isAttackingNow`).
    let _ = player;
    if world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick)
    {
        return;
    }
    // A refused ranged shot re-thinks only after Java's `NotifyAITask` delay.
    if world
        .objects
        .get_component::<components::combat::AttackThinkHold>(&object_id)
        .is_some_and(|h| h.until_tick > world.tick)
    {
        return;
    }
    // A skill queued during the swing fires before the next swing (Java
    // `thinkAttack`'s queued-skill check). Normally the `AttackFinish` task
    // consumed it already this tick — this is the in-loop backstop. A cast
    // takes over the turn; anything else interleaves with the loop.
    // `thinkAttack` checks `_queuedSkill` only; a saved move waits for its
    // `READY_TO_ACT`.
    if matches!(
        world
            .objects
            .get_component::<components::combat::QueuedAction>(&object_id),
        Some(components::combat::QueuedAction::Skill { .. })
    ) {
        run_queued_action(world, object_id, false);
        // A cast takes over; a replay refused inside `castSkill` set the
        // player IDLE (`doCast`'s failed cast), which ends the loop too.
        if world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
            || !world
                .objects
                .get_component::<components::combat::Intent>(&object_id)
                .is_some_and(|i| {
                    matches!(i.0, PlayerIntent::Attack { target_object_id: t } if t == target_object_id)
                })
        {
            return;
        }
    }

    let Some(attacker) = combatant(world, object_id) else {
        return;
    };
    let Some(target) = combatant(world, target_object_id).or(gone) else {
        return;
    };
    // `maybeMoveToPawn(target, getPhysicalAttackRange())` — the weapon's range,
    // so a bow's 500 flows through the exact same gate a dagger's 40 does.
    if maybe_move_to_pawn(
        world,
        object_id,
        target_object_id,
        &target,
        attacker.atk_range,
    ) {
        return;
    }
    // In reach: stop the chase and swing.
    position::stop_movement(world, object_id);
    // `doAutoAttack` on a target out of the world: `!isInSurroundingRegion(
    // target)` (its region is gone) → `setIntention(ACTIVE)` + `ActionFailed`.
    if left_world(world, target_object_id) {
        set_player_idle_intention(world, object_id);
        if let Some(cid) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, cid);
        }
        return;
    }
    // A siege door takes damage through the gate path (no miss/crit/shield/AI);
    // everything else goes through the shared creature swing.
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target_object_id)
    {
        do_door_swing(world, object_id, target_object_id);
    } else {
        do_auto_attack(world, object_id, target_object_id);
    }
}

/// Java widens the range gate by this much *while a follow is running*
/// (`maybeMoveToPawn`: "allow larger hit range when the target is moving").
/// It is only safe because Java evaluates a running follow rarely: when the
/// walk ends, and at the 2 s check of a long leg. [`maybe_move_to_pawn`] keeps
/// to those moments; reading the wider gate every tick would let every chase
/// engage 100 units early.
const FOLLOW_ENGAGE_SLACK: f64 = 100.0;

/// How much closer Java aims when the pawn is on the move
/// (`if (target.isMoving()) offset -= 100`), floored at
/// [`FOLLOW_MIN_OFFSET`]. Aiming *past* the reach point is what makes the
/// chase converge on a runner instead of trailing it at exactly reach.
const FOLLOW_MOVING_OFFSET: i32 = 100;

/// `maybeMoveToPawn`'s `if (offset < 5) offset = 5` floor.
const FOLLOW_MIN_OFFSET: i32 = 5;

/// `AbstractAI.moveToPawn`'s own, higher floor: `if (offset < 10) offset = 10`.
const MOVE_TO_PAWN_MIN_OFFSET: i32 = 10;

/// `_moveToPawnTimeout += 1000 / GameTimeTaskManager.MILLIS_IN_TICK` — the 1 s
/// window during which `moveToPawn` refuses to re-path toward the same pawn at
/// the same offset. Java's game tick is 100 ms, and so is ours.
const MOVE_TO_PAWN_TIMEOUT_TICKS: u64 = 10;

/// `else if (_actor.isOnGeodataPath() && (gameTicks < (_moveToPawnTimeout +
/// 10)))` — a *changed* offset still waits a second longer while the current
/// path came out of the pathfinder ("minimum time to calculate new route is 2
/// seconds").
const GEODATA_REPATH_EXTRA_TICKS: u64 = 10;

/// `Creature.moveToLocation`: `if ((ticksToMove * MILLIS_IN_TICK) > 3000)
/// schedule(notifyActionArrivedRevalidate, 2000)` — a leg longer than 3 s gets
/// one think 2 s in, while the walker is still on its way.
const REVALIDATE_MIN_LEG_TICKS: u64 = 30;
const REVALIDATE_DELAY_TICKS: u64 = 20;

/// `CreatureFollowTaskManager`: `schedulePriorityTaskAtFixedRate(new
/// CreatureFollowAttackTask(), 500, 500)` — the attack-follow task (the one
/// `startFollow(target, range)` registers with) runs on one server-wide 500 ms
/// grid. Only `addAttackFollow`'s immediate `follow()` call is off the grid.
///
/// It is the follow task, not the think, that re-aims a chase, so the grid
/// shapes two things: a walk that ended out of reach waits for the next grid
/// point (0–500 ms) before it is re-issued, and `moveToPawn`'s 1 s throttle is
/// only re-tested on grid points — the first re-aim after the click lands
/// 1.0–1.5 s in, every later one exactly 1 s apart.
const ATTACK_FOLLOW_PERIOD_MS: u64 = 500;

/// Whether this tick is one of [`ATTACK_FOLLOW_PERIOD_MS`]'s grid points.
fn attack_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(ATTACK_FOLLOW_PERIOD_MS))
}

/// `CreatureFollowTaskManager.follow`: past this the follow gives up entirely
/// ("if the target is too far — maybe also teleported") and the intention goes
/// idle, rather than starting a cross-map walk.
const FOLLOW_ABANDON_DISTANCE: f64 = 3000.0;

/// `AbstractAI.stopFollow()` — drop the actor out of the follow registry.
pub(crate) fn stop_follow(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<components::space::Following>(&object_id);
    world
        .objects
        .remove_component::<components::space::FollowRevalidate>(&object_id);
}

/// A player's `setIntention(IDLE)`, and so also its `setIntention(ACTIVE)`:
/// `PlayerAI.onIntentionActive` is `setIntention(IDLE)`, so a player never
/// takes `CreatureAI.onIntentionActive`'s already-ACTIVE early return and
/// its region check. `setIntention` runs `stopFollow()`, then
/// `CreatureAI.onIntentionIdle`: `changeIntention(IDLE)` drops the
/// intention (`PlayerAI.changeIntention` also forgets `_nextIntention`, the
/// move held back mid-swing or mid-cast), `setCastTarget(null)` (the port
/// keeps a cast's target in its `Intent`, and a gone one's last spot in
/// `CastTargetLastSeen`), `clientStopMoving(null)` and
/// `clientStopAutoAttack()`, which for a player only keeps the attack stance
/// running, as the port's stance timer does. The AI target (`AiTarget`) is
/// not touched: IDLE runs no `setTarget`.
pub(crate) fn set_player_idle_intention(world: &mut World, object_id: i32) {
    use components::combat::QueuedAction;
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    if matches!(
        world.objects.get_component::<QueuedAction>(&object_id),
        Some(QueuedAction::Move { .. })
    ) {
        world.objects.remove_component::<QueuedAction>(&object_id);
    }
    position::stop_movement(world, object_id);
}

/// `checkTargetLost`'s geodata leg for a player's walk-to-cast: moving, it
/// asks `canMoveToTarget` from where it stands to the target; standing,
/// `canSeeTarget`.
pub(crate) fn cast_target_reachable(world: &World, object_id: i32, target_object_id: i32) -> bool {
    let (Some(from), Some(to)) = (
        maybe_position(world, object_id),
        maybe_position(world, target_object_id),
    ) else {
        return true;
    };
    if position::is_moving(world, object_id) {
        world
            .geo_of(object_id)
            .can_move_to_target(from.x, from.y, from.z, to.x, to.y, to.z)
    } else {
        position::can_see_object(world, object_id, &from, target_object_id, &to)
    }
}

/// The object a player's AI holds as its target (`AbstractAI.getTarget()`).
/// While an attack, interact, follow or pick-up intention stands it is that
/// intention's target (each sets it); otherwise it is the stored `_target`
/// ([`components::combat::AiTarget`]), which outlives the intention that set
/// it: IDLE and CAST leave it alone, and a walk-to-cast makes the cast target
/// the AI target once it follows it (`startFollow` → `setTarget`) or walks to
/// it (`moveToPawn`'s `_target = pawn`).
pub(crate) fn ai_target(world: &World, object_id: i32) -> Option<i32> {
    match world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .map(|i| i.0)
    {
        Some(
            PlayerIntent::Attack { target_object_id }
            | PlayerIntent::Interact { target_object_id }
            | PlayerIntent::Follow { target_object_id },
        ) => Some(target_object_id),
        Some(PlayerIntent::PickUp { item_object_id }) => Some(item_object_id),
        Some(PlayerIntent::Cast { .. }) | None => world
            .objects
            .get_component::<components::combat::AiTarget>(&object_id)
            .map(|t| t.0),
    }
}

/// `AbstractAI.setTarget(target)` for a player's AI.
pub(crate) fn set_ai_target(world: &mut World, object_id: i32, target_object_id: i32) {
    world
        .objects
        .add_components(&object_id, components::combat::AiTarget(target_object_id));
}

/// `CreatureAI.onActionForgetObject` at a player's AI, for `object_id`
/// leaving its sight (`World.removeVisibleObject` / `switchRegion`): when the
/// AI's target is the object, `setTarget(null)`, a running follow stops
/// (`clientStopMoving` + `stopFollow`), and, the intention not being MOVE_TO,
/// `setIntention(ACTIVE)` — IDLE. The AI target may be one an ended intention
/// left behind (an attack's, under a CAST that waits rooted or a cast in
/// flight), so this can end a CAST, drop the action a good-skill cast saved
/// and clear a held-back move. MOVE_TO is the ordered walk
/// ([`position::is_move_to_intention`]); a move no intention ordered goes
/// IDLE like any other. The handler opens with its `abortCast` of a cast aimed at the
/// object. Call it before the caller's own `setTarget(null)`, as Java's
/// notify comes first.
///
/// A CAST intention aimed at the object whose walk does not follow it (the
/// caster rooted, or in a non-combat form) keeps it: Java's `_castTarget`
/// holds the object and its last coordinates, kept here as
/// [`components::combat::CastTargetLastSeen`] for [`player_cast_think`].
pub(crate) fn player_forget_object(world: &mut World, player_oid: i32, object_id: i32) {
    crate::game_loop::skills::cast::abort_cast_aimed_at(world, player_oid, object_id);
    let ai_aim = ai_target(world, player_oid);
    if ai_aim != Some(object_id)
        && matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&player_oid),
            Some(components::combat::Intent(PlayerIntent::Cast { target_object_id, .. }))
                if *target_object_id == object_id
        )
        && let Some(target) = combatant(world, object_id)
    {
        keep_last_seen(world, player_oid, object_id, &target);
    }
    if ai_aim != Some(object_id) {
        return;
    }
    world
        .objects
        .remove_component::<components::combat::AiTarget>(&player_oid);
    if position::is_move_to_intention(world, player_oid) {
        stop_follow(world, player_oid);
    } else {
        set_player_idle_intention(world, player_oid);
    }
}

/// Write `target`'s spot as `holder`'s
/// [`components::combat::CastTargetLastSeen`] for `object_id`: Java's AI
/// keeps the object itself, frozen where it left the world; the port keeps
/// its coordinates and collision radius, which is all `maybeMoveToPawn`, the
/// follow task and `launchSkill`'s range check read of it.
fn keep_last_seen(world: &mut World, holder: i32, object_id: i32, target: &Combatant) {
    world.objects.add_components(
        &holder,
        components::combat::CastTargetLastSeen {
            target_object_id: object_id,
            x: target.x,
            y: target.y,
            z: target.z,
            collision_radius: target.collision_radius,
        },
    );
}

/// Whether `holder`'s intention (attack, interact, follow, pick-up, cast) or
/// its running cast aims at `object_id`: the AI references that walk to or
/// act on the object, and so read its last spot once it has left the world.
fn intends_object(world: &World, holder: i32, object_id: i32) -> bool {
    let intended = world
        .objects
        .get_component::<components::combat::Intent>(&holder)
        .is_some_and(|i| match i.0 {
            PlayerIntent::Attack { target_object_id }
            | PlayerIntent::Interact { target_object_id }
            | PlayerIntent::Follow { target_object_id }
            | PlayerIntent::Cast {
                target_object_id, ..
            } => target_object_id == object_id,
            PlayerIntent::PickUp { item_object_id } => item_object_id == object_id,
        });
    intended
        || world
            .objects
            .get_component::<components::combat::Casting>(&holder)
            .is_some_and(|c| c.0.target_object_id == object_id)
}

/// An ATTACK intention aimed at a dead `object_id`: Java's next `thinkAttack`
/// drops it (`checkTargetLostOrDead`: `setIntention(ACTIVE)`,
/// `setTarget(null)`), which is where the forget ends too, so such a holder
/// forgets at once wherever it stands.
fn attacks_dead(world: &World, holder: i32, object_id: i32, target: &Combatant) -> bool {
    target.dead
        && matches!(
            world.objects.get_component::<components::combat::Intent>(&holder),
            Some(components::combat::Intent(PlayerIntent::Attack { target_object_id }))
                if *target_object_id == object_id
        )
}

/// A player leaving the world (`decayMe`) while intentions or running casts
/// aim at it: Java's `removeVisibleObject` notifies only the creatures in the
/// surrounding regions, so a holder out of view keeps the object in its AI,
/// standing where it logged out: the walk goes on there (the follow, with its
/// 3000 give-up), and the arrival refuses it (`doAutoAttack`'s
/// `isInSurroundingRegion`, `doCast`; the interact refusal is a J fix, see
/// [`player_interact_think`]), or a FOLLOW stands there. Every such holder
/// gets that last spot as its [`components::combat::CastTargetLastSeen`];
/// the ones in view then run their forget, which ends the intention or
/// re-writes the spot. An attack on a dead leaver is dropped by the next
/// think (`checkTargetLostOrDead`), which needs no spot.
pub(crate) fn keep_leaving_target_spot(world: &mut World, object_id: i32) {
    let Some(target) = combatant(world, object_id) else {
        return;
    };
    let mut holders = object_holders(world, object_id);
    holders.retain(|&holder| {
        intends_object(world, holder, object_id) && !attacks_dead(world, holder, object_id, &target)
    });
    for holder in holders {
        keep_last_seen(world, holder, object_id, &target);
    }
}

/// The players other than `object_id` whose intention, AI target or running
/// cast is `object_id`.
fn object_holders(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &components::combat::Intent)>(|(p, i)| {
            let aimed = match i.0 {
                PlayerIntent::Attack { target_object_id }
                | PlayerIntent::Interact { target_object_id }
                | PlayerIntent::Follow { target_object_id }
                | PlayerIntent::Cast {
                    target_object_id, ..
                } => target_object_id == object_id,
                PlayerIntent::PickUp { item_object_id } => item_object_id == object_id,
            };
            if aimed {
                holders.push(p.object_id);
            }
        });
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &components::combat::AiTarget)>(|(p, t)| {
            if t.0 == object_id && !holders.contains(&p.object_id) {
                holders.push(p.object_id);
            }
        });
    world
        .objects
        .for_each_mut::<(&crate::model::Player, &components::combat::Casting)>(|(p, c)| {
            if c.0.target_object_id == object_id && !holders.contains(&p.object_id) {
                holders.push(p.object_id);
            }
        });
    holders.retain(|&h| h != object_id);
    holders
}

/// `World.removeVisibleObject(object, oldRegion)` at the players' AIs, for an
/// object leaving the world (an NPC's despawn or decay, a ground item taken
/// or decayed, an NPC teleport's `decayMe`) from `view_region`:
/// [`player_forget_object`] for every player whose AI holds `object_id`,
/// whose running cast aims at it, or whose intention does, **in view** —
/// standing in a region around `view_region` (any instance: the region sets
/// are shared).
///
/// A holder out of view is not notified, so its AI keeps the object, frozen
/// at its last spot: the holder gets the spot as its
/// [`components::combat::CastTargetLastSeen`], its walk goes on there (the
/// follow, with its 3000 give-up), and the arrival refuses the gone object
/// (`doAutoAttack`'s `isInSurroundingRegion`, `doCast`, `doPickupItem`'s
/// `isSpawned`; the interact refusal is a J fix, see
/// [`player_interact_think`]), a FOLLOW stands there, and a running cast
/// goes on to its launch, which refuses it ([`gone_target_spot`]). An AI
/// target an ended intention left behind stays as it is. The exception is an
/// ATTACK on a dead NPC, which Java's next think drops: it forgets now. An
/// NPC teleport keeps the live object for such a holder (Java's AI holds the
/// same object), and the spot is not read while the object has a position.
pub(crate) fn players_forget_object(
    world: &mut World,
    object_id: i32,
    view_region: crate::model::region::RegionKey,
) {
    // A ground item is a plain `WorldObject`: only its position is kept.
    let spot = combatant(world, object_id)
        .or_else(|| maybe_position(world, object_id).map(|p| stationary_pawn(&p)));
    for holder in object_holders(world, object_id) {
        let out_of_view = position::region_cell_of(world, holder)
            .is_some_and(|r| !crate::model::region::regions_adjacent(view_region, r));
        let attacks_dead = spot
            .as_ref()
            .is_some_and(|t| attacks_dead(world, holder, object_id, t));
        if out_of_view && !attacks_dead {
            if let Some(target) = spot.as_ref()
                && intends_object(world, holder, object_id)
            {
                keep_last_seen(world, holder, object_id, target);
            }
            continue;
        }
        player_forget_object(world, holder, object_id);
    }
}

/// `Creature.moveToLocation` / `moveToNextRoutePoint`: `if ((ticksToMove *
/// MILLIS_IN_TICK) > 3000) schedule(new NotifyAITask(this,
/// ARRIVED_REVALIDATE), 2000)` — for every leg, a player's or an NPC's.
/// `ticks` is the leg's `ticksToMove`.
pub(crate) fn arm_arrived_revalidate(world: &mut World, object_id: i32, ticks: u64) {
    if ticks > REVALIDATE_MIN_LEG_TICKS {
        world.scheduler.schedule(
            world.tick + REVALIDATE_DELAY_TICKS,
            ScheduledTask::ArrivedRevalidate { object_id },
        );
    }
}

/// `notifyActionArrivedRevalidate`: `if (isMoving()) notifyActionThink()`.
/// A player's think only reads a running follow's engage gate and a routed
/// plain chase's re-aim here (it thinks every tick otherwise), so this marks
/// them for this tick's think. An NPC thinks now
/// (`CreatureAI.onActionArrivedRevalidate` → `onActionThink`).
pub(crate) fn arrived_revalidate(world: &mut World, object_id: i32) {
    if crate::game_loop::combat::is_npc_oid(object_id) {
        crate::game_loop::npc::ai::on_npc_arrived_revalidate(world, object_id);
        return;
    }
    let Some(on_route) = world
        .objects
        .get_component::<components::space::Movement>(&object_id)
        .map(|components::space::Movement(m)| m.geo_path.is_some())
    else {
        return;
    };
    if world
        .objects
        .has_component::<components::space::Following>(&object_id)
    {
        world
            .objects
            .add_components(&object_id, components::space::FollowRevalidate);
    }
    if on_route {
        world
            .objects
            .add_components(&object_id, components::space::RouteRevalidate);
    }
}

/// A plain `moveToPawn` chase (no follow: a ground item, a door) walking the
/// geodata route its own search found (any segment, the last included).
/// Java's think re-aims it only on the player's AI events — the 2 s
/// `ARRIVED_REVALIDATE` of a leg, the arrival at the route's end — while the port's player think runs every tick, so
/// between those the think leaves the route alone: no re-aim, and no
/// `ActionFailed` for a re-aim onto the route's own cell (round 27). True
/// when this think must not re-aim; a pending revalidate is consumed.
fn waits_on_route(world: &mut World, object_id: i32, target_object_id: i32) -> bool {
    let on_route = world
        .objects
        .get_component::<components::space::Movement>(&object_id)
        .is_some_and(|components::space::Movement(m)| m.geo_path.is_some());
    let own_chase = world
        .objects
        .get_component::<components::space::MoveToPawnState>(&object_id)
        .is_some_and(|s| s.target_object_id == target_object_id);
    let revalidate = world
        .objects
        .remove_component::<components::space::RouteRevalidate>(&object_id)
        .is_some();
    on_route && own_chase && !revalidate
}

/// Port of `CreatureAI.maybeMoveToPawn(target, offsetValue)` — the one helper
/// Java runs for `thinkAttack`, `thinkCast`, `thinkInteract` and `thinkPickUp`
/// alike. Only `offsetValue` differs between them (`getPhysicalAttackRange()`,
/// `getMagicalAttackRange(skill)` = the skill's cast range, or the flat 36 of
/// the two interaction paths), which is exactly why short-range and bow
/// engagements — and attacks versus casts — must not drift apart: they are the
/// same code with a different number.
///
/// Returns `true` when a movement must be done, i.e. the caller should return
/// and retry on a later tick; `false` when the actor is in range and should act
/// now.
///
/// `target` is the caller's already-resolved pawn (the pick-up path chases a
/// ground item, which is a plain `WorldObject` with no collision radius of its
/// own — Java's `offsetWithCollision` only adds the target's radius
/// `if (target.isCreature())`).
fn maybe_move_to_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) -> bool {
    if offset_value < 0 {
        return false; // skill radius -1: unlimited, never walk
    }
    let Some(actor) = combatant(world, object_id) else {
        return false;
    };
    let reach = offset_value as f64 + actor.collision_radius + target.collision_radius;
    let distance = distance_2d(&actor, target);

    // `target.isCreature() && !target.isDoor()` — only a creature is
    // followed. A siege gate or a ground item is walked to with a plain
    // `moveToPawn`, so it never enters the follow registry and therefore never
    // earns the hysteresis below (`isFollowing()` is false for it). A
    // creature that has left the world is still the object Java's AI holds,
    // standing at its last spot ([`gone_target_spot`]): it is followed too,
    // with the 3000 give-up and the +100 band. A gone ground item (the
    // pick-up's) is still not a creature.
    let followable = if maybe_position(world, target_object_id).is_some() {
        world
            .objects
            .has_component::<components::stats::Vitals>(&target_object_id)
            && !world
                .objects
                .has_component::<crate::model::door::Door>(&target_object_id)
    } else {
        gone_target_spot(world, object_id, target_object_id).is_some()
            && !matches!(
                world
                    .objects
                    .get_component::<components::combat::Intent>(&object_id),
                Some(components::combat::Intent(PlayerIntent::PickUp { .. }))
            )
    };

    let following = world
        .objects
        .get_component::<components::space::Following>(&object_id)
        .copied()
        .filter(|f| f.target_object_id == target_object_id);
    if followable && let Some(follow) = following {
        // The port thinks every tick; Java thinks about a running follow only
        // when the walk has ended (`notifyActionArrived`, from the movement
        // manager or the follow task) or at the 2 s revalidate. In between,
        // only the follow task runs, so the walker keeps walking — even past
        // the point where the gate would already pass.
        let walking = world
            .objects
            .has_component::<components::space::Movement>(&object_id);
        let revalidate = world
            .objects
            .has_component::<components::space::FollowRevalidate>(&object_id);
        if walking && !revalidate {
            if attack_follow_task_due(world.tick) {
                follow_step(world, object_id, target_object_id, target, follow.offset);
            }
            return true;
        }
        world
            .objects
            .remove_component::<components::space::FollowRevalidate>(&object_id);
        // `if (isFollowing())`: engage anywhere inside `reach + 100`, and stop
        // following. The next think starts from the strict gate again — swing,
        // chase, swing against a fleeing target. Out of the band the think
        // itself does nothing (`return true`): the walk is re-issued by the
        // follow task at its next grid point.
        if distance > reach + FOLLOW_ENGAGE_SLACK {
            if attack_follow_task_due(world.tick) {
                follow_step(world, object_id, target_object_id, target, follow.offset);
            }
            return true;
        }
        stop_follow(world, object_id);
        return false;
    }

    // A plain chase walking its own route is not looked at between its think
    // moments, the in-range gate included: a picker crossing into reach
    // mid-route walks on to the next one (round 28).
    if !followable && waits_on_route(world, object_id, target_object_id) {
        return true;
    }

    if distance <= reach {
        stop_follow(world, object_id);
        return false;
    }

    // `isMovementDisabled() || getMoveSpeed() <= 0` — rooted, paralyzed,
    // overloaded, or simply unable to move. Java is deliberately asymmetric
    // here: an ATTACK intention gives up (`setIntention(AI_INTENTION_IDLE)`),
    // every other intention keeps standing there waiting for the block to lift.
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
    {
        if matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&object_id),
            Some(components::combat::Intent(PlayerIntent::Attack { .. }))
        ) {
            world
                .objects
                .remove_component::<components::combat::Intent>(&object_id);
        }
        stop_follow(world, object_id);
        return true;
    }

    // "while flying there is no move to cast": a player who would have to walk
    // into range to finish a cast is refused outright while transformed into a
    // **non-combat** form, rather than walked there. `checkTransformed(t ->
    // !t.isCombat())` in Java — so an untransformed player, or one in a COMBAT
    // form (89 of the 174 templates on this dist), is unaffected.
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(PlayerIntent::Cast { .. }))
    ) {
        let non_combat_form = world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .filter(|p| p.transform_id != 0)
            .and_then(|p| world.data.transforms.get(p.transform_id))
            .is_some_and(|tr| !tr.combat);
        if non_combat_form {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_sm_and_action_failed(
                    world,
                    cid,
                    sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
                    &[],
                );
            }
            return true;
        }
    }

    let mut offset = offset_value;
    if followable {
        // `startFollow(target, offset)`. A moving pawn is chased 100 units
        // deeper so the walk actually catches it.
        if world
            .objects
            .has_component::<components::space::Movement>(&target_object_id)
        {
            offset -= FOLLOW_MOVING_OFFSET;
        }
        offset = offset.max(FOLLOW_MIN_OFFSET);
        world.objects.add_components(
            &object_id,
            components::space::Following {
                target_object_id,
                offset,
            },
        );
        // `startFollow` → `setTarget(target)`.
        set_ai_target(world, object_id, target_object_id);
        // `addAttackFollow` runs `follow()` once immediately, so the walk
        // starts on this think rather than waiting for the next task period.
        follow_step(world, object_id, target_object_id, target, offset);
    } else {
        stop_follow(world, object_id);
        chase_pawn(world, object_id, target_object_id, target, offset);
    }
    true
}

/// One pass of `CreatureFollowTaskManager.follow(creature, range)` — the 500 ms
/// task that does the actual walking for a registered follow, while
/// `maybeMoveToPawn` only decides whether to engage.
///
/// Its range test is deliberately unlike the engage gate's: **3D**, and
/// **centre to centre** with no collision radii. Past
/// [`FOLLOW_ABANDON_DISTANCE`] it gives the intention up rather than start a
/// cross-map walk — Java's "if the target is too far (maybe also teleported)".
fn follow_step(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    follow_range: i32,
) {
    let Some(actor) = combatant(world, object_id) else {
        return;
    };
    let (dx, dy, dz) = (
        (target.x - actor.x) as f64,
        (target.y - actor.y) as f64,
        (target.z - actor.z) as f64,
    );
    let distance_3d = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance_3d <= follow_range as f64 {
        return; // already inside the follow range: the task does nothing
    }
    if distance_3d > FOLLOW_ABANDON_DISTANCE {
        // `ai.setIntention(IDLE)`: the walk stops too (`clientStopMoving`),
        // with no `ActionFailed`.
        set_player_idle_intention(world, object_id);
        return;
    }
    chase_pawn(world, object_id, target_object_id, target, follow_range);
}

/// A target `target_object_id` that has left the world, as `holder`'s AI
/// still reads it: standing at its last spot, with its collision radius
/// ([`components::combat::CastTargetLastSeen`]). `None` while the object has
/// a position (it is read live then) or when no spot was kept for it.
pub(crate) fn gone_target_spot(
    world: &World,
    holder: i32,
    target_object_id: i32,
) -> Option<Combatant> {
    if maybe_position(world, target_object_id).is_some() {
        return None;
    }
    let seen = world
        .objects
        .get_component::<components::combat::CastTargetLastSeen>(&holder)
        .copied()
        .filter(|s| s.target_object_id == target_object_id)?;
    Some(Combatant {
        collision_radius: seen.collision_radius,
        ..stationary_pawn(&components::space::Position {
            x: seen.x,
            y: seen.y,
            z: seen.z,
            heading: 0,
        })
    })
}

/// Java's `!isSpawned()` for an AI's target: the object has no position
/// any more (despawned, logged out), or it is an NPC kept outside the world
/// (`withdraw_npc`: no `RegionCell`, a decayed minion waiting to respawn).
fn left_world(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_none()
        || (world
            .objects
            .has_component::<crate::model::npc::Npc>(&object_id)
            && position::region_cell_of(world, object_id).is_none())
}

/// [`maybe_move_to_pawn`] with the pawn resolved from the store — the shape
/// every caller but the ground-item pick-up path wants.
fn maybe_move_to_pawn_oid(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    offset_value: i32,
) -> bool {
    let Some(target) = combatant(world, target_object_id) else {
        return false;
    };
    maybe_move_to_pawn(world, object_id, target_object_id, &target, offset_value)
}

/// `AbstractAI.moveToPawn(pawn, offsetValue)` — walk to `offset_value` of the
/// pawn's **centre** (collision radii belong to the range *test*, not to the
/// destination) and broadcast `MoveToPawn` carrying that same raw offset.
///
/// The NPC chase (`AttackableAI.thinkAttack`) reaches `moveToLocation` through
/// its own call and deliberately *does* pass a radii-inclusive range, so the
/// radii question lives at the call sites, not here.
///
/// The leg goes through the player half of `moveToLocation`'s geodata block
/// ([`chase_geodata`]): the attack chase is clamped, the others search.
fn chase_pawn(
    world: &mut World,
    object_id: i32,
    target_object_id: i32,
    target: &Combatant,
    offset_value: i32,
) {
    // `if (offset < 10) offset = 10;` — `moveToPawn`'s own floor, one notch
    // above `maybeMoveToPawn`'s 5.
    let offset = offset_value.max(MOVE_TO_PAWN_MIN_OFFSET);

    // "prevent possible extra calls to this function, also don't send
    // movetopawn packets too often": while already walking toward this same
    // pawn, a re-path at an unchanged offset waits out the 1 s timeout, and a
    // *changed* offset still waits 2 s if the current path came from geodata.
    if world
        .objects
        .has_component::<components::space::Movement>(&object_id)
        && let Some(state) = world
            .objects
            .get_component::<components::space::MoveToPawnState>(&object_id)
            .copied()
        && state.target_object_id == target_object_id
    {
        let on_geodata_path = world
            .objects
            .get_component::<components::space::Movement>(&object_id)
            .is_some_and(|components::space::Movement(m)| m.geo_path.is_some());
        if state.offset == offset {
            if world.tick < state.timeout_tick {
                return;
            }
        } else if on_geodata_path && world.tick < state.timeout_tick + GEODATA_REPATH_EXTRA_TICKS {
            return;
        }
    }

    // "Set AI movement data", ahead of the move: `_clientMovingToPawnOffset
    // = offset; _target = pawn; _moveToPawnTimeout = gameTicks + 1000 /
    // MILLIS_IN_TICK` — Java's game tick is 100 ms, the same as ours.
    let state = components::space::MoveToPawnState {
        target_object_id,
        offset,
        timeout_tick: world.tick + MOVE_TO_PAWN_TIMEOUT_TICKS,
    };
    // One path search at a time toward the same pawn: the think runs every
    // tick, and Java's search is synchronous (it never has one in flight).
    if world
        .objects
        .has_component::<components::space::PathWait>(&object_id)
        && world
            .objects
            .get_component::<components::space::MoveToPawnState>(&object_id)
            .is_some_and(|s| s.target_object_id == target_object_id && s.offset == offset)
    {
        return;
    }
    world.objects.add_components(&object_id, state);
    set_ai_target(world, object_id, target_object_id);

    let Some(attacker) = combatant(world, object_id) else {
        return;
    };
    let Some((dest_x, dest_y, dest_z, heading)) =
        pawn_destination(&attacker, target, offset as f64)
    else {
        return;
    };
    let Some(start) = maybe_position(world, object_id).map(|p| (p.x, p.y, p.z)) else {
        return;
    };
    // A chase is never a keyboard walk (F269).
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
    {
        p.cursor_key_movement = false;
    }
    let Some(dest) = chase_geodata(world, object_id, start, (dest_x, dest_y, dest_z)) else {
        return;
    };
    begin_chase_move(
        world,
        object_id,
        start,
        dest,
        heading,
        target_object_id,
        target,
        offset,
    );
}

/// The player half of `Creature.moveToLocation`'s geodata block for a
/// `moveToPawn` leg. `Some(destination)` to walk now, `None` when the leg
/// went to the path worker or was refused.
///
/// The attack chase is Java's `directMove` (`isPlayer() && intention ==
/// ATTACK`): its destination is clamped by `getValidLocation` and it never
/// searches. Every other chase (cast, follow, pick-up, talk) is clamped
/// unless it is over 3000 away or a fall, and searches when the clamp cut
/// more than 30 units off; the reply lands in [`take_chase_path_reply`].
/// Then "Verify destination" takes `getValidLocation`'s x, y and z, and a
/// leg the clamps left under 1 unit sets the intention to IDLE.
fn chase_geodata(
    world: &mut World,
    object_id: i32,
    start: (i32, i32, i32),
    dest: (i32, i32, i32),
) -> Option<(i32, i32, i32)> {
    let flying = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(crate::model::Player::is_flying);
    let in_vehicle = world
        .objects
        .has_component::<crate::model::boat::InVehicle>(&object_id);
    if flying || position::is_in_water(world, object_id) || in_vehicle {
        return Some(dest);
    }
    let (mut x, mut y, mut z) = dest;
    let dist = |x: i32, y: i32| f64::from(x - start.0).hypot(f64::from(y - start.1));
    let original_distance = dist(x, y);
    let mut distance = original_distance;
    if world.path_finding > 0 {
        // "isOnGeodataPath": a re-aim onto the cell the current route already
        // heads for is refused; any other one leaves the route.
        let gtx = world.geo.get_geo_x(dest.0);
        let gty = world.geo.get_geo_y(dest.1);
        let mut same_cell = false;
        if let Some(components::space::Movement(m)) = world
            .objects
            .get_component_mut::<components::space::Movement>(&object_id)
            && let Some(gp) = &m.geo_path
            && gp.has_next()
        {
            same_cell = gp.gtx == gtx && gp.gty == gty;
            if !same_cell {
                m.geo_path = None;
            }
        }
        if same_cell {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_action_failed(world, cid);
            }
            return None;
        }
        let direct = matches!(
            world
                .objects
                .get_component::<components::combat::Intent>(&object_id),
            Some(components::combat::Intent(PlayerIntent::Attack { .. }))
        );
        let falling = start.2 - z > 300 && distance < 300.0;
        if direct || (distance <= 3000.0 && !falling) {
            // `if (!isPlayer()) z = destination.getZ()`: the player keeps z.
            let (vx, vy, _) = world
                .geo_of(object_id)
                .get_valid_location(start.0, start.1, start.2, x, y, z);
            x = vx;
            y = vy;
            distance = dist(x, y);
        }
        if !direct
            && original_distance - distance > 30.0
            && !crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        {
            let seq = world.next_path_seq();
            world
                .objects
                .add_components(&object_id, components::space::PathWait { seq });
            let _ = world.path.send(crate::geo::worker::PathRequest {
                seq,
                client_id: helpers::client_for_player(world, object_id).unwrap_or(0),
                object_id,
                from: start,
                to: dest,
                playable: true,
                attackable: false,
                instance: helpers::instance_of(world, object_id),
            });
            return None;
        }
    }
    // "Verify destination when using mouse movement and no path is found."
    if distance < 3000.0 && !(start.2 - z > 300 && distance < 300.0) {
        (x, y, z) = world
            .geo_of(object_id)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
        distance = dist(x, y);
    }
    if distance < 1.0 {
        chase_goes_idle(world, object_id);
        return None;
    }
    Some((x, y, z))
}

/// `moveToLocation`'s "no distance to go through" for a player:
/// `setIntention(IDLE)` (the walk and the auto-attack stop) and
/// `ActionFailed`.
fn chase_goes_idle(world: &mut World, object_id: i32) {
    set_player_idle_intention(world, object_id);
    if let Some(cid) = helpers::client_for_player(world, object_id) {
        helpers::send_action_failed(world, cid);
    }
}

/// The path worker's reply to a player chase's search (`PathEvent`, through
/// `handle_path_result`). `false` when the request was not a chase's (the
/// last move order was a `moveTo`, which zeroed the offset), and the caller
/// handles it as a click's.
///
/// With a route the caller starts it (`MoveToLocation`), and `moveToPawn`
/// zeroes the offset (`_clientMovingToPawnOffset = 0`), which is what holds
/// a changed-offset re-aim back 2 s on a route. With none the chase goes
/// straight, through "Verify destination", and announces `MoveToPawn`.
pub(crate) fn take_chase_path_reply(
    world: &mut World,
    object_id: i32,
    to: (i32, i32, i32),
    routed: bool,
) -> bool {
    let Some(state) = world
        .objects
        .get_component::<components::space::MoveToPawnState>(&object_id)
        .copied()
        .filter(|s| s.offset != 0)
    else {
        return false;
    };
    if routed {
        if let Some(s) = world
            .objects
            .get_component_mut::<components::space::MoveToPawnState>(&object_id)
        {
            s.offset = 0;
        }
        return false;
    }
    let Some(start) = maybe_position(world, object_id).map(|p| (p.x, p.y, p.z)) else {
        return true;
    };
    // A ground item is a plain `WorldObject`: only its position is read. A
    // target gone from the world is walked to at its last spot.
    let Some(target) = combatant(world, state.target_object_id)
        .or_else(|| maybe_position(world, state.target_object_id).map(|p| stationary_pawn(&p)))
        .or_else(|| gone_target_spot(world, object_id, state.target_object_id))
    else {
        return true;
    };
    let (mut x, mut y, mut z) = to;
    let distance = f64::from(x - start.0).hypot(f64::from(y - start.1));
    if distance < 3000.0 && !(start.2 - z > 300 && distance < 300.0) {
        (x, y, z) = world
            .geo_of(object_id)
            .get_valid_location(start.0, start.1, start.2, x, y, z);
    }
    if f64::from(x - start.0).hypot(f64::from(y - start.1)) < 1.0 {
        chase_goes_idle(world, object_id);
        return true;
    }
    let heading = movement::calculate_heading(f64::from(to.0 - start.0), f64::from(to.1 - start.1));
    begin_chase_move(
        world,
        object_id,
        start,
        (x, y, z),
        heading,
        state.target_object_id,
        &target,
        state.offset,
    );
    true
}

/// The tail of a player's `moveToPawn` leg on no route: store the move, arm
/// the 2 s revalidate of a leg over 3 s, and broadcast `MoveToPawn` with
/// the raw offset.
#[allow(clippy::too_many_arguments)]
fn begin_chase_move(
    world: &mut World,
    object_id: i32,
    start: (i32, i32, i32),
    (dest_x, dest_y, dest_z): (i32, i32, i32),
    heading: i32,
    target_object_id: i32,
    target: &Combatant,
    offset: i32,
) {
    let Some(speed) = world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .map(components::stats::Speeds::move_speed)
    else {
        return;
    };
    if speed <= 0.0 {
        return;
    }
    let distance = f64::from(dest_x - start.0).hypot(f64::from(dest_y - start.1));
    // `ticksToMove = (int) (TICKS_PER_SECOND * distance / speed)`.
    let total_ticks = (10.0 * distance / speed) as u64;
    let start_tick = world.tick;
    arm_arrived_revalidate(world, object_id, total_ticks);
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    world.objects.add_components(
        &object_id,
        components::space::Movement(MoveData {
            start_x: start.0,
            start_y: start.1,
            start_z: start.2,
            dest_x,
            dest_y,
            dest_z,
            start_tick,
            total_ticks,
            speed,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    let pkt = server_packets::move_to_pawn(
        object_id,
        target_object_id,
        offset,
        start.0,
        start.1,
        start.2,
        target.x,
        target.y,
        target.z,
    );
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

/// `Creature.moveToLocation`'s offset handling: the point `offset_value − 5`
/// from the target on the mover→target line, plus the facing heading. `None`
/// when the walk is already over — Java notifies `EVT_ARRIVED` and returns
/// without moving whenever `distance − offset <= 0`.
///
/// `offset_value` is a distance from the target's **centre**; whether collision
/// radii were folded into it is the caller's business (`maybeMoveToPawn` keeps
/// them out, `AttackableAI.thinkAttack` puts them in).
pub(crate) fn pawn_destination(
    mover: &Combatant,
    target: &Combatant,
    offset_value: f64,
) -> Option<(i32, i32, i32, i32)> {
    let dx = (target.x - mover.x) as f64;
    let dy = (target.y - mover.y) as f64;
    let dz = (target.z - mover.z) as f64;
    let distance = (dx * dx + dy * dy).sqrt();
    // "approximation for moving closer when z coordinates are different" — a
    // target up a slope is walked to more tightly, since part of the offset is
    // spent on the height difference the 2D geometry can't see.
    let offset = (offset_value - dz.abs()).max(5.0);
    if distance < 1.0 || distance - offset <= 0.0 {
        return None;
    }
    // Land 5 units inside the offset (Java: "due to rounding error, we have to
    // move a bit closer to be in range") — aiming at the exact boundary can
    // round to a point just outside it, wedging the chase in an arrive/re-path
    // loop that never satisfies the range gate. Java's own arithmetic:
    // `distance -= (offset - 5); x = curX + (int) (distance * cos)`, the
    // offset destination truncated toward zero.
    let (sin, cos) = (dy / distance, dx / distance);
    let travel = distance - (offset - 5.0);
    let dest_x = mover.x + (travel * cos) as i32;
    let dest_y = mover.y + (travel * sin) as i32;
    let heading = movement::calculate_heading(dx, dy);
    Some((dest_x, dest_y, target.z, heading))
}

/// `PlayerAI.thinkCast` for the walk-to-cast leg: chase into the skill's cast
/// range (`maybeMoveToPawn(target, getMagicalAttackRange(skill))`), then
/// `doCast` — `castSkill`'s checks (MP, reuse, the target handler with no
/// message, …) and nothing of `useMagic`'s. Java casts at the intention's
/// cast target even if the player re-targeted mid-walk, with the skill
/// `useMagic` handed the AI.
pub(crate) fn player_cast_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Cast {
        skill_id,
        skill_level,
        skill_sub_level,
        ctrl,
        shift,
        target_object_id,
    })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    if helpers::is_dead(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, skill_sub_level)
        .or_else(|| world.data.skill_data.get(skill_id, skill_level))
        .cloned()
    else {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
        return;
    };
    // `checkTargetLost`: only a lost (null) cast target drops the intention,
    // and the AI's never is — a dead one is walked to, and the arrival's
    // `doCast` refuses it (a target handler that wants the living) or casts
    // (a resurrection).
    //
    // `checkTargetLost`'s geodata leg, for a skill with a negative effect and
    // an affect range: a moving player that can no longer walk to the target
    // (`canMoveToTarget`), or a standing one that cannot see it
    // (`canSeeTarget`), goes IDLE. J, fixed: Java reads the AI's `_skill`,
    // which the interact and pick-up thinks also run with the last cast's
    // skill still set; the port applies the leg to the cast it belongs to.
    if skill.is_bad()
        && skill.affect_range > 0
        && !cast_target_reachable(world, object_id, target_object_id)
    {
        set_player_idle_intention(world, object_id);
        // "Notify the target": `setCastTarget(null)`, `setTarget(null)`.
        world
            .objects
            .remove_component::<components::combat::AiTarget>(&object_id);
        return;
    }
    // `maybeMoveToPawn(target, getMagicalAttackRange(skill))` — the same helper
    // `thinkAttack` uses, with the skill's cast range in place of the weapon's
    // attack range. Its reach (`castRange` + both collision radii, 2D) is the
    // one `in_cast_range` applies, so arriving here means `castSkill`'s range
    // test passes too.
    //
    // A cast target that has left the world: in view, a walk that followed
    // it (or walked to it) made it the AI target, so the forget ended the
    // CAST ([`player_forget_object`]). One that did not — the caster was
    // rooted, or in a non-combat form — or one out of view
    // ([`players_forget_object`]) still holds the CAST, and Java's
    // `_castTarget` still holds the object at its last coordinates: once
    // free the caster walks there, and the arrival's `doCast` refuses it
    // (`ActionFailed`, IDLE). With no last spot kept (it left before this
    // CAST was set), a running walk is walked out and `doCast` refuses.
    let walking = if maybe_position(world, target_object_id).is_some() {
        maybe_move_to_pawn_oid(world, object_id, target_object_id, skill.cast_range)
    } else if let Some(pawn) = gone_target_spot(world, object_id, target_object_id) {
        maybe_move_to_pawn(world, object_id, target_object_id, &pawn, skill.cast_range)
    } else {
        position::is_moving(world, object_id)
    };
    if walking {
        return;
    }
    // Arrived: consume the intention, stop the chase leg (`clientStopMoving`
    // in `thinkCast`), and cast.
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    crate::game_loop::skills::cast::do_cast(
        world,
        client_id,
        object_id,
        &skill,
        target_object_id,
        ctrl,
        shift,
    );
}

/// Shared entry for "the player wants to talk to this NPC but
/// `Npc.canInteract` failed" (out of `target::INTERACTION_DISTANCE`): Java's
/// `NpcAction` sets `AI_INTENTION_INTERACT`, which `CreatureAI.onIntentionInteract`
/// turns into an immediate `moveToPawn` — mirrored here by setting the intent
/// and thinking it once synchronously, same as `start_attack_intent`.
pub(crate) fn start_interact_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    // `CreatureAI.onIntentionInteract`'s REST branch — a seated player doesn't
    // walk over. Paired with the sitting leg of `target::can_interact`
    // (`Npc.canInteract`), this reproduces Java exactly: sitting fails
    // `canInteract`, so the click falls through to `AI_INTENTION_INTERACT`,
    // which REST then refuses. Net effect — clicking an NPC while seated does
    // nothing at all, near or far.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        return;
    }
    // `if (_actor.isAllSkillsDisabled() || _actor.isCastingNow())` →
    // `clientActionFailed()`: no walk is started, nothing is kept for later.
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Interact { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    player_interact_think(world, object_id);
}

/// `CreatureFollowNormalTask`'s period: one server-wide 1000 ms schedule.
pub(crate) const NORMAL_FOLLOW_PERIOD_MS: u64 = 1000;

/// Whether this tick is one of [`NORMAL_FOLLOW_PERIOD_MS`]'s grid points.
pub(crate) fn normal_follow_task_due(tick: u64) -> bool {
    tick.is_multiple_of(ms_to_ticks(NORMAL_FOLLOW_PERIOD_MS))
}

/// `setIntention(Intention.FOLLOW, target)` for a player —
/// `CreatureAI.onIntentionFollow`: refused with `ActionFailed` while seated,
/// with all skills disabled or casting, unable to move, dead, or aimed at
/// itself; otherwise the intention is set and `startFollow(target)` runs its
/// first pass at once (`addNormalFollow` calls `follow`). The
/// `clientStopAutoAttack` only keeps a player's attack stance running, which
/// the port's stance timer does already.
pub(crate) fn start_follow_intent(world: &mut World, object_id: i32, target_object_id: i32) {
    let refused = crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
        || crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id)
        || world
            .objects
            .get_component::<components::stats::Speeds>(&object_id)
            .is_none_or(|s| s.move_speed() <= 0.0)
        || target_is_dead(world, object_id)
        || object_id == target_object_id;
    if refused {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::Follow { target_object_id }),
    );
    set_ai_target(world, object_id, target_object_id);
    player_follow_pass(world, object_id, target_object_id);
}

/// The FOLLOW intention between passes: `PlayerAI` does not think about
/// FOLLOW, so only the follow task's grid points move the player.
fn player_follow_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Follow { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    if normal_follow_task_due(world.tick) {
        player_follow_pass(world, object_id, target_object_id);
    }
}

/// `CreatureFollowTaskManager.follow(player, -1)`: a fresh `Rnd.get(50, 100)`
/// range measured centre to centre in 3D; outside it, `moveToPawn` back to
/// that range; the target gone or more than 3000 away sets IDLE
/// (`setIntention(IDLE)`: the walk stops with the intention). A target that
/// left the world out of view is still the AI's, standing at its last spot
/// ([`gone_target_spot`]): the follow walks there and stands.
fn player_follow_pass(world: &mut World, object_id: i32, target_object_id: i32) {
    let (Some(actor), Some(target)) = (
        combatant(world, object_id),
        combatant(world, target_object_id)
            .or_else(|| gone_target_spot(world, object_id, target_object_id)),
    ) else {
        set_player_idle_intention(world, object_id);
        return;
    };
    let range = world.draw_range(50, 100);
    let (dx, dy, dz) = (
        (target.x - actor.x) as f64,
        (target.y - actor.y) as f64,
        (target.z - actor.z) as f64,
    );
    let distance_3d = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance_3d <= f64::from(range) {
        return;
    }
    if distance_3d > FOLLOW_ABANDON_DISTANCE {
        set_player_idle_intention(world, object_id);
        return;
    }
    chase_pawn(world, object_id, target_object_id, &target, range);
}

/// `PlayerAI.thinkInteract`: chase to `maybeMoveToPawn(target, 36)` range,
/// then hand back to `interact_with_npc` for a fully re-validated interaction
/// — Java's `Player.doInteract` re-dispatches `target.onAction(this)`, which
/// re-runs the same click handler now that `canInteract` (250 units) passes
/// comfortably inside this 36-unit arrival range.
fn player_interact_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::Interact { target_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // `thinkInteract`: `if (isAllSkillsDisabled() || isCastingNow()) return;`
    // — a stunned, sleeping or paralysed player keeps the intention and acts
    // on it once free.
    if helpers::is_dead(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    // Target gone → Java `checkTargetLost` → `setIntention(ACTIVE)`: IDLE.
    // One that left the world out of view is still the AI's, at its last
    // spot ([`gone_target_spot`]), and is walked to.
    let Some(target) = combatant(world, target_object_id)
        .or_else(|| gone_target_spot(world, object_id, target_object_id))
    else {
        set_player_idle_intention(world, object_id);
        return;
    };
    const INTERACT_APPROACH_RANGE: i32 = 36;
    if maybe_move_to_pawn(
        world,
        object_id,
        target_object_id,
        &target,
        INTERACT_APPROACH_RANGE,
    ) {
        return;
    }
    // Arrived at a target out of the world. Java's `doInteract` runs
    // `target.onAction(player)` on it all the same: `NpcClick` opens the
    // chat window of the despawned NPC (a logged-out player's store list),
    // then `WorldObject.onAction`'s `ActionFailed` and `setIntention(IDLE)`.
    // J, fixed: a gone target is not talked to; the `ActionFailed` and IDLE
    // stay.
    if left_world(world, target_object_id) {
        if let Some(cid) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, cid);
        }
        set_player_idle_intention(world, object_id);
        return;
    }
    // Arrived: stop the chase leg and re-run the interact click.
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    // `Player.doInteract` → `target.onAction(this)` again. Only the
    // chat/interact branch reaches here (attackable targets chase via the
    // attack loop, not this walk-to-interact path), so the dontMove flag is
    // moot.
    if world
        .objects
        .has_component::<crate::model::static_object::StaticObj>(&target_object_id)
    {
        target::read_static_object(world, client_id, target_object_id);
        return;
    }
    // `DoorClick`: the clan-hall or fortress owner arrived at the door.
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target_object_id)
    {
        target::door_click_interact(world, client_id, object_id, target_object_id);
        return;
    }
    target::interact_with_npc(world, client_id, object_id, target_object_id);
}

/// `maybeMoveToPawn`'s offset for the pick-up/interact think loops — Java
/// `PlayerAI.thinkPickUp` passes 36, on top of which `maybeMoveToPawn` adds the
/// actor's collision radius (a ground item is not a `Creature`, so it
/// contributes none of its own).
const PICKUP_APPROACH_RANGE: i32 = 36;

/// `CreatureAI.onIntentionPickUp` — the ground-item click. Java never picks up
/// on the spot: the click only *sets* `AI_INTENTION_PICK_UP` and fires
/// `moveToPawn(object, 20)`; the lift happens later in `thinkPickUp`, once
/// `maybeMoveToPawn(target, 36)` reports the player has arrived.
pub(crate) fn start_pickup_intent(world: &mut World, object_id: i32, item_object_id: i32) {
    // `if (getIntention() == AI_INTENTION_REST) { clientActionFailed(); return; }`
    // — loot stays on the floor until the player stands up.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    // `if (_actor.isAllSkillsDisabled() || _actor.isCastingNow())` — same
    // refusal, same bare ActionFailed.
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        if let Some(client_id) = helpers::client_for_player(world, object_id) {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    // `changeIntention(AI_INTENTION_PICK_UP, object)` replaces whatever was
    // running, so an attack loop in progress ends here. (Java's preceding
    // `clientStopAutoAttack()` sends nothing for a player — it only tops up the
    // attack-stance task — so there is no packet to port.)
    stop_follow(world, object_id);
    world
        .objects
        .remove_component::<components::combat::MoveToIntent>(&object_id);
    world.objects.add_components(
        &object_id,
        components::combat::Intent(PlayerIntent::PickUp { item_object_id }),
    );
    set_ai_target(world, object_id, item_object_id);
    // Java's `moveToPawn(object, 20)` fires from the intention itself; thinking
    // once synchronously reaches the same place via `thinkPickUp`, and also
    // lifts the item immediately when the player already stands on it.
    player_pickup_think(world, object_id);
}

/// `PlayerAI.thinkPickUp`: chase to `maybeMoveToPawn(target, 36)` range, then
/// `setIntention(AI_INTENTION_IDLE)` + `Player.doPickupItem`.
fn player_pickup_think(world: &mut World, object_id: i32) {
    let Some(components::combat::Intent(PlayerIntent::PickUp { item_object_id })) = world
        .objects
        .get_component::<components::combat::Intent>(&object_id)
        .copied()
    else {
        return;
    };
    // `Player.doPickupItem`'s `isAlikeDead()` guard plus thinkPickUp's own
    // `isAllSkillsDisabled() || isCastingNow()` bail (which does *not* drop the
    // intention — the walk resumes once the cast ends).
    if helpers::is_dead(world, object_id)
        || crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        return;
    }
    // `checkTargetLost` — someone else got there first, or it decayed, in
    // view of this player: the forget set it IDLE. Out of view the AI still
    // holds the item at its last spot ([`gone_target_spot`]) and walks there.
    let gone = gone_target_spot(world, object_id, item_object_id);
    let item_gone = gone.is_some();
    let item = match (
        maybe_position(world, item_object_id),
        world
            .objects
            .has_component::<components::commerce::GroundItem>(&item_object_id),
    ) {
        // The item is a plain `WorldObject`, so `maybeMoveToPawn` adds only
        // the picker's collision radius to the 36-unit offset — and never
        // follows it, which is why a pick-up gets none of the moving-target
        // slack a creature chase does.
        (Some(item_pos), true) => stationary_pawn(&item_pos),
        _ => {
            let Some(spot) = gone else {
                set_player_idle_intention(world, object_id);
                return;
            };
            spot
        }
    };
    if maybe_move_to_pawn(
        world,
        object_id,
        item_object_id,
        &item,
        PICKUP_APPROACH_RANGE,
    ) {
        return;
    }
    // Arrived: `setIntention(AI_INTENTION_IDLE)` then `doPickupItem`, which
    // itself sends the `StopMove` that ends the walk client-side.
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    position::stop_movement(world, object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    if item_gone {
        gone_pickup_refused(world, client_id, object_id);
        return;
    }
    crate::game_loop::items::ground_items::pickup_ground_item(
        world,
        client_id,
        object_id,
        item_object_id,
    );
}

/// `Player.doPickupItem` on an item that left the world out of the picker's
/// view: past the trade gate (`YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING`
/// and `ActionFailed`), `ActionFailed`, `StopMove` to the picker, then the
/// `!target.isSpawned()` refusal's own `ActionFailed`.
fn gone_pickup_refused(world: &mut World, client_id: u32, object_id: i32) {
    set_player_idle_intention(world, object_id);
    if world
        .objects
        .has_component::<components::commerce::Trade>(&object_id)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_CANNOT_PICK_UP_OR_USE_ITEMS_WHILE_TRADING,
            &[],
        );
        return;
    }
    helpers::send_action_failed(world, client_id);
    if let Some(pos) = maybe_position(world, object_id) {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    helpers::send_action_failed(world, client_id);
}

// ---------------------------------------------------------------------------
// The swing (`Creature.doAutoAttack` → scheduled hit)
// ---------------------------------------------------------------------------

// Moved from helpers: the post-cast queued-action replay.
/// Fire the held-back action — the tail of Java `SkillCaster.stopCasting`
/// (queued skill → `useMagic`, else `EVT_FINISH_CASTING` → the saved MOVE_TO)
/// and of `EVT_READY_TO_ACT` at swing end. Each replay re-enters the normal
/// handler pipeline, so it re-validates everything exactly like a fresh
/// click. No-op while still busy (casting or mid-swing) or dead — the slot
/// stays for the later stop.
///
/// `after_cast` tells the two stops apart where Java does: a queued skill's
/// CAST intention drops an equip held back mid-cast, and `thinkAttack` drops
/// a queued skill the player has no MP to start, without a word.
pub(crate) fn run_queued_action(world: &mut World, object_id: i32, after_cast: bool) {
    use crate::model::components::combat::{AttackState, Casting, PendingEquip, QueuedAction};
    let action = world
        .objects
        .get_component::<QueuedAction>(&object_id)
        .copied();
    let equip = world
        .objects
        .get_component::<PendingEquip>(&object_id)
        .copied();
    if action.is_none() && equip.is_none() {
        return;
    }
    if world.objects.has_component::<Casting>(&object_id)
        || world
            .objects
            .get_component::<AttackState>(&object_id)
            .is_some_and(|st| st.attack_end_tick > world.tick)
        || helpers::is_dead(world, object_id)
    {
        return;
    }
    world.objects.remove_component::<QueuedAction>(&object_id);
    world.objects.remove_component::<PendingEquip>(&object_id);
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    if let Some(PendingEquip { item_object_id }) = equip
        && !(after_cast && matches!(action, Some(QueuedAction::Skill { .. })))
    {
        crate::game_loop::items::use_equipable_item(world, client_id, object_id, item_object_id);
    }
    let Some(action) = action else {
        return;
    };
    match action {
        QueuedAction::Move { x, y, z } => {
            // `setIntention(MOVE_TO)`: `stopFollow()`, then `onIntentionMoveTo`
            // — `changeIntention(MOVE_TO)` replaces the intention a mid-swing
            // click left standing. Still skill-disabled (stunned, asleep,
            // paralysed, skill-blocked), it answers `ActionFailed` and saves
            // the move again: after a cast (`onActionFinishCasting`) the saved move
            // stays; at a swing's end `onActionReadyToAct` sets
            // `_nextIntention = null` right after, so it is gone.
            position::on_intention_move_to(world, client_id, object_id, (x, y, z));
            if !after_cast {
                world.objects.remove_component::<QueuedAction>(&object_id);
            }
        }
        QueuedAction::Skill {
            skill_id,
            ctrl,
            shift,
        } => {
            // `PlayerAI.thinkAttack`: "Check if player has the needed MP for
            // the queued skill" — short of it the skill is forgotten and the
            // attack goes on.
            if !after_cast {
                let level = world
                    .objects
                    .get_component::<components::skills::SkillBook>(&object_id)
                    .and_then(|b| b.0.get(&skill_id).copied())
                    .unwrap_or(1);
                let needed = world
                    .data
                    .skill_data
                    .get(skill_id, level)
                    .map_or(0, |s| s.mp_initial_consume);
                let mp = world
                    .objects
                    .get_component::<components::stats::Vitals>(&object_id)
                    .map_or(0.0, |v| v.cur_mp);
                if mp < f64::from(needed) {
                    return;
                }
                // "Recharge shots": `if (!isChargedShot(SOULSHOTS) &&
                // !isChargedShot(BLESSED_SOULSHOTS)) rechargeShots(true,
                // false, false)` before the queued skill goes off.
                if !world
                    .objects
                    .get_component::<crate::model::Player>(&object_id)
                    .is_some_and(|p| p.is_charged_shot(crate::model::ShotType::Soulshots))
                {
                    crate::game_loop::items::recharge_shots(world, object_id, true, false, false);
                }
            }
            crate::game_loop::skills::cast::use_magic(
                world, client_id, object_id, skill_id, ctrl, shift,
            );
        }
    }
}
