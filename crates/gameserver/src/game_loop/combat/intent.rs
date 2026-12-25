//! Player combat intentions: the attack request and its click paths, the per-tick
//! intent sweep (`player_combat_tick`), the attack and cast thinks, and the
//! post-cast queued-action replay. The chase, the AI target, the siege-door swing
//! and the interact/follow/pick-up intentions live in the child modules.

use super::combatant;
use super::do_auto_attack;
use super::target;
use super::target_is_dead;
use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;
use data::model::components;

use crate::game_loop::space::position;
use data::model::PlayerIntent;

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets::sm_ids;

pub(crate) mod ai_target;
pub(crate) mod chase;
pub(crate) mod door;
pub(crate) mod interact;
use ai_target::{
    cast_target_reachable, gone_target_spot, left_world, set_ai_target, set_player_idle_intention,
};
use chase::{maybe_move_to_pawn, maybe_move_to_pawn_oid, stop_follow};
use door::do_door_swing;
use interact::{player_follow_think, player_interact_think, player_pickup_think};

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
        .has_component::<data::model::Player>(&object_id)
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
            .has_component::<data::model::Player>(&pkt.object_id)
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
            .get_component::<data::model::components::combat::ItemTargetRef>(&object_id)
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
            .get_component::<data::model::Player>(&object_id)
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
/// has `allowPeaceAttack` (see [`target::attackable::npc_can_be_attacked`]). Also the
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
        .has_component::<data::model::Player>(&target_object_id)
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
        .has_component::<data::model::Player>(&target_object_id);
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
        let attackable = target::attackable::is_auto_attackable(world, object_id, target_object_id)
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
    target::attackable::npc_can_be_attacked(world, target_oid)
        || world
            .objects
            .get_component::<data::model::Player>(&attacker_oid)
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
        .for_each_mut::<(&data::model::Player, &components::space::Following)>(|(p, _)| {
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
        .for_each_mut::<(&data::model::Player, &components::combat::Intent)>(|(p, _)| {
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
/// [`chase_pawn`](chase::chase_pawn).
fn player_attack_think(world: &mut World, object_id: i32) {
    let Some(player) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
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
        .has_component::<data::model::door::Door>(&target_object_id)
    {
        do_door_swing(world, object_id, target_object_id);
    } else {
        do_auto_attack(world, object_id, target_object_id);
    }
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
    use data::model::components::combat::{AttackState, Casting, PendingEquip, QueuedAction};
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
            position::requests::on_intention_move_to(world, client_id, object_id, (x, y, z));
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
                    .get_component::<data::model::Player>(&object_id)
                    .is_some_and(|p| p.is_charged_shot(data::model::ShotType::Soulshots))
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
