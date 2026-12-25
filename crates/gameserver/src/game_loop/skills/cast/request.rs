//! The "player clicked a skill" pipeline: the two `RequestMagicSkillUse`
//! packets, `Player.useMagic` (`use_magic_on`), and the `setIntention(CAST)`
//! / `doCast` halves it hands over to.

use super::check_skill_reuse;
use super::in_cast_range;
use super::known_skill_level;
use super::resolve_cast_target;
use super::start_casting;
use super::target_state;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::components;

use crate::game_loop::skills::effects::apply_skill_effects;
use crate::game_loop::space::position;
use crate::model::Player;

use crate::model::skill::target::OperateType;
use crate::model::skill::target::TargetType;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;
/// Port of `clientpackets/RequestMagicSkillUse.runImpl`: parse and hand to
/// `use_magic`.
/// `CommonSkill.HAIR_ACCESSORY_SET`.
const HAIR_ACCESSORY_SET: i32 = 17192;

pub(crate) fn handle_request_magic_skill_use(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestMagicSkillUse::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // "Do not cast non transform skills when transformed": a form that cannot
    // use weapon stats (`canUseWeaponStats()` — anything but COMBAT and
    // MODE_CHANGE) casts only its transform skills (`hasTransformSkill`): what
    // the form granted and the collection skills `onTransform` adds. The
    // packet's own gate; the queued replay and the ground packet go to
    // `useMagic` without it.
    let transform_refuses = world
        .objects
        .get_component::<Player>(&object_id)
        .filter(|p| p.transform_id != 0)
        .and_then(|p| world.data.transforms.get(p.transform_id))
        .is_some_and(|t| !t.kind.weapon_overrides_base())
        && !crate::game_loop::admin::transforms::transform_skill_ids(world, object_id)
            .is_some_and(|ids| ids.contains(&pkt.magic_id));
    // The packet's earlier refusals — unknown skill, `isBlockActionUseSkill`,
    // airship — are answered inside `use_magic` (the queued replay shares
    // them); they only decide here whether the transform gate and
    // `onActionRequest` are reached, as in Java's order.
    let packet_refuses = known_skill_level(world, object_id, pkt.magic_id)
        .or(
            (pkt.magic_id == HAIR_ACCESSORY_SET || (1566..=1569).contains(&pkt.magic_id))
                .then_some(1),
        )
        .and_then(|level| world.data.skill_data.get(pkt.magic_id, level))
        .is_none_or(|s| s.block_action_use_skill)
        || crate::game_loop::space::airships::in_air_ship(world, object_id);
    if !packet_refuses {
        if transform_refuses {
            helpers::send_action_failed(world, client_id);
            return;
        }
        // `player.onActionRequest()`, after the packet's refusals and before
        // `useMagic`: a cast refused there still ends spawn protection.
        crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);
    }
    use_magic(
        world,
        client_id,
        object_id,
        pkt.magic_id,
        pkt.ctrl_pressed,
        pkt.shift_pressed,
    );
}

/// `World.getVisibleObjectsInRange(caster, Npc.class, range)` filtered to the
/// condition's id list — the sweep half of `OpExistNpcSkillCondition`.
pub(crate) fn op_exist_npc_around(
    world: &World,
    caster_oid: i32,
    cond: &crate::model::skill::condition::OpExistNpcCondition,
) -> bool {
    let Some(region) = position::region_cell_of(world, caster_oid) else {
        return false;
    };
    let Some(origin) = maybe_position(world, caster_oid) else {
        return false;
    };
    let range = cond.range as f64;
    world.npcs_visible_from(region).into_iter().any(|oid| {
        let listed = world
            .objects
            .get_component::<crate::model::npc::Npc>(&oid)
            .is_some_and(|n| cond.npc_ids.contains(&n.npc_id));
        listed
            && crate::geo::distance::within_3d_xyz(world, oid, origin.x, origin.y, origin.z, range)
    })
}

/// Java `Player.getCurrentSkillWorldPosition()`: the last aimed ground point,
/// `None` for anyone who never aimed one (and for every non-player).
pub(crate) fn skill_world_position(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    let ground = world
        .objects
        .get_component::<crate::model::components::space::GroundSkillTarget>(&object_id)?;
    Some((ground.x, ground.y, ground.z))
}

/// Port of `RequestExMagicSkillUseGround` (ex 0x41): store the aimed world
/// position (Java `Player._currentSkillWorldPosition` — never cleared, only
/// overwritten), face it ("normally magicskilluse packet turns char client
/// side but for these skills, it doesn't"), then enter the normal `useMagic`
/// path — the `Ground.java` target leg resolves the caster as sentinel from
/// there.
pub(crate) fn handle_request_magic_skill_use_ground(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some(pkt) = cp::combat::RequestExMagicSkillUseGround::read(ex_body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `if (player.getSkillLevel(_skillId) <= 0)` and `if (skill == null)`:
    // an unknown skill is refused before the aimed point is stored or the
    // caster turns toward it.
    let known = known_skill_level(world, object_id, pkt.skill_id)
        .is_some_and(|level| level > 0 && world.data.skill_data.get(pkt.skill_id, level).is_some());
    if !known {
        helpers::send_action_failed(world, client_id);
        return;
    }
    world.objects.add_components(
        &object_id,
        crate::model::components::space::GroundSkillTarget {
            x: pkt.x,
            y: pkt.y,
            z: pkt.z,
        },
    );
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = crate::model::movement::calculate_heading(
            (pkt.x - pos.x) as f64,
            (pkt.y - pos.y) as f64,
        );
    }
    if let Some(pos) = maybe_position(world, object_id) {
        // `Broadcast.toKnownPlayers(player, new ValidateLocation(player))` —
        // bystanders only, the caster's own client already turned.
        broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::validate_location(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    use_magic(
        world,
        client_id,
        object_id,
        pkt.skill_id,
        pkt.ctrl_pressed,
        pkt.shift_pressed,
    );
}

/// `!AltKarmaPlayerCanTeleport && getReputation() < 0`: the half of Java's
/// teleport ban that is about the player. `useMagic` and `UseItem` pair it
/// with a teleport effect.
pub(crate) fn karma_forbids_teleport(world: &World, object_id: i32) -> bool {
    !world.cfg.character.alt_karma_player_can_teleport
        && world
            .objects
            .get_component::<crate::model::Player>(&object_id)
            .is_some_and(|p| p.reputation < 0)
}

/// Java `Skill.getAttachedSkill(creature)`, its stance half: the first buff
/// whose skill is in `attach_toggle_group_id`'s group picks the
/// `attach_skills` entry it requires, cast at `min(maxLevel, level)` and the
/// clicked skill's sub-level. `None` when nothing is attached. The double-cast
/// half is unreachable here — no skill on this dist carries a `DoubleCast`
/// effect, so `DOUBLE_CAST` is never set.
pub(crate) fn attached_skill(
    world: &World,
    object_id: i32,
    skill: &crate::model::skill::Skill,
) -> Option<crate::model::skill::Skill> {
    if skill.attach_toggle_group_id <= 0 || skill.attach_skills.is_empty() {
        return None;
    }
    let buffs = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&object_id)?;
    let toggle = buffs.0.iter().find(|b| {
        world
            .data
            .skill_data
            .get(b.skill_id, b.skill_level)
            .is_some_and(|s| s.toggle_group_id == skill.attach_toggle_group_id)
    })?;
    let &(_, attached_id) = skill
        .attach_skills
        .iter()
        .find(|&&(required, _)| required == toggle.skill_id)?;
    let data = &world.data.skill_data;
    let level = data.max_level(attached_id).min(skill.level);
    data.get_enchanted(attached_id, level, skill.sub_level)
        .or_else(|| data.get(attached_id, level))
        .cloned()
}

/// Port of `Player.useMagic`, entered from the packet handler and from the
/// queued-skill replay (`run_queued_action`).
pub(crate) fn use_magic(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    magic_id: i32,
    ctrl: bool,
    shift: bool,
) {
    use_magic_on(world, client_id, object_id, magic_id, ctrl, shift, None);
}

/// `use_magic` with an optional pre-resolved target: the automation re-enters
/// here with a target of its own; everything else about the click is
/// validated from scratch.
///
/// This is `Player.useMagic` alone — the player's state, the target handler
/// (with its messages), `checkCondition` and the queue — ending in
/// `setIntention(CAST)` ([`set_cast_intention`]). The cast's own checks are
/// `Creature.doCast` → `SkillCaster.castSkill` ([`do_cast`]), which the
/// think runs in range: at once for a click in range, on the walk's arrival
/// otherwise.
pub(crate) fn use_magic_on(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    magic_id: i32,
    ctrl: bool,
    shift: bool,
    forced_target: Option<i32>,
) {
    use server_packets::sm_ids;

    // The dead can't cast (`useMagic`'s `isDead()`).
    if helpers::is_dead(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Unknown skill → ActionFailed (RequestMagicSkillUse.runImpl).
    //
    // Java asks `getKnownSkill`, which is one map holding both the learned
    // skills and everything granted with `addSkill(…, false)`. This port keeps
    // the transient grants apart so they cannot be persisted, so the lookup has
    // to consult both: without the `OptionSkills` fallback an augment's active
    // skill appears on the bar (it is in the `SkillList`) and then answers
    // every click with `ActionFailed`.
    //
    // Java lets two unknown ids through at level 1: the hair accessory
    // toggle (17192) and the class-change skills 1566–1569, which the
    // client's class panel casts without anyone learning them.
    let Some(skill_level) = known_skill_level(world, object_id, magic_id)
        .or((magic_id == HAIR_ACCESSORY_SET || (1566..=1569).contains(&magic_id)).then_some(1))
    else {
        helpers::send_action_failed(world, client_id);
        return;
    };
    // An enchanted skill resolves to its sub-level variant (Java's known
    // skill IS the enchanted instance); the plain instance backs sub 0 and
    // any sub the data lacks.
    let sub_level = world
        .objects
        .get_component::<crate::model::components::skills::SkillEnchants>(&object_id)
        .and_then(|e| e.0.get(&magic_id).copied())
        .unwrap_or(0);
    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(magic_id, skill_level, sub_level)
        .or_else(|| world.data.skill_data.get(magic_id, skill_level))
        .cloned()
    else {
        return;
    };
    // `RequestMagicSkillUse`: "Skill is blocked from player use." — the
    // `blockActionUseSkill` skills (152 levels on this dist) are cast by
    // the server alone.
    if skill.block_action_use_skill {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `Player.useMagic`: "Support for wizard skills with stances (Fire, Water,
    // Wind, Earth)" — under a stance, an Elemental Spike/Crash/… casts as the
    // stance's variant, and every check below is the variant's. The queue
    // slot keeps the clicked id, so its replay resolves the variant again
    // against the stance then up; the walk-to-cast intent keeps the variant
    // (the AI's `_skill`).
    let skill = attached_skill(world, object_id, &skill).unwrap_or(skill);

    // No casting while stunned, asleep or paralyzed, or while a script has
    // locked skills outright (the TvT freeze) — but for a skill that may be
    // cast while disabled (`Player.useMagic`'s `!canCastWhileDisabled() &&
    // hasBlockActions()`, then `isSkillDisabled`'s whitelist).
    if super::reuse::is_disabled_by_state(world, object_id, &skill) {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `RequestMagicSkillUse`: "Avoid Use of Skills in AirShip."
    if crate::game_loop::space::airships::in_air_ship(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::THIS_ACTION_IS_PROHIBITED_WHILE_MOUNTED_OR_ON_AN_AIRSHIP,
            &[],
        );
        return;
    }
    // Passive → ActionFailed (useMagic); toggles/unsupported targeting are
    // not castable yet and are consumed silently, same as before.
    if skill.operate_type == OperateType::Passive {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // "If Alternate rule Karma punishment is set to true, forbid skill Return
    // to player with Karma."
    if karma_forbids_teleport(world, object_id) && skill.has_teleport_effect() {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // "players mounted on pets cannot use any toggle skills".
    if skill.operate_type == OperateType::Toggle
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.mount_type != 0)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `Player.useMagic`'s "Alter skills" step, right after the passive check:
    // any cast withdraws a live chain-skill offer, a seated one and a toggle
    // being switched off included (`RequestMagicSkillUse` hands every click
    // to `useMagic`; the switch-off is `useMagic`'s toggle branch below).
    crate::game_loop::skills::alter::clear_on_use(world, object_id);
    // `Player.useMagic`: "Check if fishing and trying to use non-fishing
    // skills." No skill on this dist has a FISHING/FISHING_START effect, so
    // every skill is refused, a toggle being switched off too, with the
    // message and no `ActionFailed`.
    if crate::game_loop::activities::fishing::is_fishing(world, object_id) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ONLY_FISHING_SKILLS_MAY_BE_USED_AT_THIS_TIME,
        );
        return;
    }
    // `if (_observerMode)`: the message, then `ActionFailed`. Java's one flag
    // covers the Olympiad spectator too.
    if is_observer(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::OBSERVERS_CANNOT_PARTICIPATE,
            &[],
        );
        return;
    }
    // `isSkillDisabled(usedSkill)`'s reuse half, ahead of the chair and the
    // toggle branch: a toggle on reuse cannot be switched off either.
    if !check_skill_reuse(world, client_id, object_id, &skill) {
        return;
    }
    // `Player.useMagic`: "Check if the caster is sitting" — a seated player may
    // cast nothing at all, passive-or-not, toggle-or-not, and is told so.
    // This gate is *not* the 2.5 s `SitBlock` animation block checked above:
    // that one expires while the character stays seated, which is why a sitting
    // player could cast freely a couple of seconds after sitting down.
    if crate::game_loop::character::sit_stand::is_resting(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            sm_ids::YOU_CANNOT_MOVE_WHILE_SITTING,
            &[],
        );
        return;
    }
    // `Player.useMagic`'s toggle branch: recasting a live toggle switches it
    // **off** and casts nothing; otherwise a toggle in a group first stops the
    // others in that group, then goes on like any skill — the target handler,
    // `checkCondition`, the queue, `setIntention(CAST)` and `doCast`, whose
    // `SkillCaster.run` triggers it at once ([`do_cast`]).
    //
    // A necessary toggle (`isNecessaryToggle()` — the Borna and elemental/
    // Holy/Dark Stances) is the exception to the first half: recasting it
    // still casts nothing, but leaves it on.
    if skill.operate_type == OperateType::Toggle {
        let already_on = world
            .objects
            .get_component::<crate::model::components::skills::Buffs>(&object_id)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == skill.id));
        if already_on {
            if !skill.necessary_toggle {
                crate::game_loop::skills::effects::handle_buff_expire(world, object_id, skill.id);
            }
            helpers::send_action_failed(world, client_id);
            return;
        }
        if skill.toggle_group_id > 0 {
            // `EffectList.stopAllTogglesOfGroup` — the group is mutually
            // exclusive, so switching this one on drops its siblings.
            let siblings: Vec<i32> = world
                .objects
                .get_component::<crate::model::components::skills::Buffs>(&object_id)
                .map(|b| {
                    b.0.iter()
                        .map(|x| x.skill_id)
                        .filter(|&id| {
                            world
                                .data
                                .skill_data
                                .get(id, 1)
                                .is_some_and(|s| s.toggle_group_id == skill.toggle_group_id)
                        })
                        .collect()
                })
                .unwrap_or_default();
            for sibling in siblings {
                crate::game_loop::skills::effects::handle_buff_expire(world, object_id, sibling);
            }
        }
    } else if !matches!(
        skill.operate_type,
        OperateType::Active | OperateType::Channeling
    ) {
        return;
    }
    // "Check if the player uses Fake Death skill. Note: do not check this
    // before TOGGLE reset."
    if helpers::is_fake_death(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // The target handlers that return null with no message of their own;
    // `useMagic` answers `target == null` with a bare ActionFailed.
    if skill.target_type.resolves_to_nothing()
        || (skill.target_type == TargetType::MyMentor
            && super::target::my_mentor(world, object_id).is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `useMagic`: a GROUND cast with no stored world position (the client
    // always sends ex 0x41 first, which stores one) is refused with a bare
    // ActionFailed — no system message.
    if skill.target_type == TargetType::Ground
        && !world
            .objects
            .has_component::<crate::model::components::space::GroundSkillTarget>(&object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `usedSkill.getTarget(this, forceUse, dontMove, true)`: the target
    // handler, with its messages.
    let Some(caster_pos) = maybe_position(world, object_id) else {
        return;
    };
    let caster_target =
        forced_target.or_else(|| crate::game_loop::combat::target::current(world, object_id));
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let target_oid = match resolve_cast_target(
        world,
        player,
        &caster_pos,
        caster_target,
        &skill,
        ctrl,
        shift,
    ) {
        Ok(oid) => oid,
        Err(crate::game_loop::skills::cast::target::SILENT_REFUSAL) => {
            helpers::send_action_failed(world, client_id);
            return;
        }
        Err(sm_id) => {
            helpers::send_sm_and_action_failed(world, client_id, sm_id, &[]);
            return;
        }
    };

    // Shift-click is Java's `dontMove`, and the target handlers `useMagic`
    // runs test it with a *different* metric from the walk gate in
    // `set_cast_intention`: `if (dontMove &&
    // (creature.calculateDistance2D(target) > skill.getCastRange()))` — raw
    // centre-to-centre 2D, **no collision radii**. So the refusal is strictly
    // tighter than the range that would have been walked into, and a
    // shift-cast that survives it never wants to move.
    if shift
        && skill.cast_range > 0
        && target_oid != object_id
        && let Some((tx, ty, _, _)) = target_state(world, target_oid)
    {
        let (dx, dy) = ((tx - caster_pos.x) as f64, (ty - caster_pos.y) as f64);
        if dx * dx + dy * dy > (skill.cast_range as f64).powi(2) {
            helpers::send_sm_and_action_failed(
                world,
                client_id,
                sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
                &[],
            );
            return;
        }
    }

    // `Player.useMagic`: `skill.checkCondition(this, target)` — every
    // `<conditions>`/`<targetConditions>` entry, evaluated here because the
    // target-scoped ones need the *resolved* target (G34 S1). The inline
    // `OpExistNpc` and transform gates that used to sit further up are now two
    // of these; the ordering change is Java's own.
    if let Err(refusal) =
        crate::game_loop::skills::conditions::check_cast(world, object_id, &skill, target_oid)
    {
        crate::game_loop::skills::conditions::send_refusal(
            world, client_id, object_id, &skill, target_oid, &refusal,
        );
        // "Upon failed conditions, next action is called." J, fixed: Java's
        // CAST next action sets the CAST intention, and the AI's cast path
        // (`SkillCaster.castSkill`) never asks `checkCondition` again, so the
        // 12 `nextAction CAST` skills go off past the condition that just
        // refused them. The port leaves a refused cast refused; only the
        // ATTACK next action follows.
        if skill.next_action == crate::model::skill::NextAction::Attack
            && target_oid != object_id
            && crate::game_loop::combat::target::is_auto_attackable(world, object_id, target_oid)
        {
            crate::game_loop::combat::resume_attack_intent(world, object_id, target_oid);
        }
        return;
    }

    // Busy — mid-cast or mid-swing (`useMagic`'s `isAttackingNow() ||
    // isCastingNow()` branch): park the click in the queue slot instead of
    // dropping it; it replays with full re-validation when the cast stops
    // (`stop_casting`) or the swing ends (`AttackFinish`/`thinkAttack`).
    // Java checks MP only after this, so a low-MP click still queues.
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if mid_swing
        || world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
    {
        world.objects.add_components(
            &object_id,
            components::combat::QueuedAction::Skill {
                skill_id: magic_id,
                ctrl,
                shift,
            },
        );
        helpers::send_action_failed(world, client_id);
        return;
    }

    set_cast_intention(world, client_id, object_id, &skill, target_oid, ctrl, shift);
}

/// `getAI().setIntention(CAST, skill, target, item, forceUse, dontMove)` for a
/// player: `PlayableAI.onIntentionCast` (the Blessing of Protection pair and
/// the cursed-weapon check), `CreatureAI.onIntentionCast`'s wait for a
/// running swing, then [`change_intention_to_cast`]. Entered from `useMagic`
/// and from `stopCasting`'s `nextAction CAST` re-entry, which sets the
/// intention without `useMagic`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_cast_intention(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    // `PlayableAI.onIntentionCast`: a bad skill aimed at a playable runs the
    // Blessing of Protection pair, then the cursed-weapon check, before the
    // intention is set.
    if skill.is_bad()
        && (world.objects.has_component::<Player>(&target_oid)
            || world
                .objects
                .has_component::<crate::model::components::summons::ServitorOf>(&target_oid))
        && (crate::game_loop::combat::pvp::protection_blessing_blocks(world, object_id, target_oid)
            || crate::game_loop::combat::pvp::cursed_weapon_blocks(
                world, object_id, target_oid, true,
            ))
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            &[],
        );
        return;
    }

    // `CreatureAI.onIntentionCast`: a swing still running holds the CAST
    // back — a `CastTask` at the swing's end (aborting a swing running then)
    // runs `changeIntentionToCast`. `useMagic` queues a click made mid-swing,
    // so only the `nextAction CAST` re-entry can meet one.
    if let Some(attack_end_tick) = world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .map(|st| st.attack_end_tick)
        .filter(|&end| end > world.tick)
    {
        world.scheduler.schedule(
            attack_end_tick,
            crate::scheduler::ScheduledTask::CastTask {
                object_id,
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                target_object_id: target_oid,
                ctrl,
                shift,
            },
        );
        return;
    }
    change_intention_to_cast(world, client_id, object_id, skill, target_oid, ctrl, shift);
}

/// `CreatureAI.CastTask.run`, at the end of the swing that held a CAST
/// back: `if (isAttackingNow()) abortAttack()`, then
/// `changeIntentionToCast` with the skill the intention was set with.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_cast_task(
    world: &mut World,
    object_id: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, skill_sub_level)
        .or_else(|| world.data.skill_data.get(skill_id, skill_level))
        .cloned()
    else {
        return;
    };
    crate::game_loop::combat::attack::abort_attack(world, object_id);
    change_intention_to_cast(world, client_id, object_id, &skill, target_oid, ctrl, shift);
}

/// `CreatureAI.changeIntentionToCast` and the think it notifies:
/// `setCastTarget`, `changeIntention(CAST)`, then `PlayerAI.thinkCast`'s
/// first pass — walk out of range, else `doCast`.
#[allow(clippy::too_many_arguments)]
fn change_intention_to_cast(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    // `setCastTarget(target)`: a gone target's last spot belongs to the old.
    world
        .objects
        .remove_component::<components::combat::CastTargetLastSeen>(&object_id);
    // `changeIntention(CAST)`: a held non-attack-weapon refusal is over — the
    // ATTACK intention resumes after the cast — and a couple social parked on
    // the cast's end is dropped.
    world
        .objects
        .remove_component::<components::combat::AttackDormant>(&object_id);
    crate::game_loop::social::couple_action::on_intention(world, object_id, true);

    let Some(caster_pos) = maybe_position(world, object_id) else {
        return;
    };
    // Cast-range gate (`thinkCast`'s `maybeMoveToPawn`: out of range the AI
    // walks first). This one *does* carry the collision radii —
    // `Util.checkIfInRange` adds both.
    let out_of_range = skill.cast_range > 0
        && target_oid != object_id
        && !in_cast_range(
            world,
            object_id,
            &caster_pos,
            target_oid,
            skill.cast_range,
            false,
        );

    // The first `thinkCast`'s `checkTargetLost` geodata leg, for a cast that
    // needs no walk (the walk's thinks run it in `player_cast_think`, the
    // arrival included): a skill with a negative effect and an affect range
    // whose target the caster cannot see (standing) or walk to (moving) goes
    // IDLE, with no packet. A GROUND cast takes `maybeMoveToPosition`
    // instead and never asks.
    if !out_of_range
        && skill.target_type != TargetType::Ground
        && skill.is_bad()
        && skill.affect_range > 0
        && !crate::game_loop::combat::cast_target_reachable(world, object_id, target_oid)
    {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
        // "Notify the target": `setCastTarget(null)`, `setTarget(null)`.
        world
            .objects
            .remove_component::<crate::model::components::combat::AiTarget>(&object_id);
        return;
    }

    if out_of_range {
        // The fresh CAST intention replaces whatever walk-to-cast was in
        // flight; the think walks, and its arrival runs `doCast`.
        crate::game_loop::combat::stop_follow(world, object_id);
        world.objects.add_components(
            &object_id,
            components::combat::Intent(crate::model::PlayerIntent::Cast {
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                ctrl,
                shift,
                target_object_id: target_oid,
            }),
        );
        // Start walking immediately — the first leg shouldn't wait a tick.
        crate::game_loop::combat::player_cast_think(world, object_id);
        return;
    }

    do_cast(world, client_id, object_id, skill, target_oid, ctrl, shift);
}

/// `Creature.doCast(skill, item, ctrlPressed, shiftPressed)` for a player in
/// range of its cast target: `SkillCaster.castSkill` — the Olympiad
/// countdown, `checkUseConditions`, the target handler again with no message
/// (`getTarget(…, false)`), the monster-buff gate and the range test — and on
/// a refusal `ActionFailed.get(castingType)` and `setIntention(ACTIVE)`: IDLE
/// for a player, so an attack it interrupts, a follow and a walk all end.
/// Nothing of `useMagic` runs here: the walk's arrival (`player_cast_think`)
/// and the `nextAction CAST` re-entry reach it without it.
///
/// `target_oid` is the AI's cast target. `thinkCast` hands it over by
/// selecting it for the call when the player's selection differs — but only
/// when the selection is not empty, so a player who cleared the selection
/// mid-walk casts at null, and a handler that wants a target refuses. J,
/// fixed: the port casts at the cast target either way, as the swap means.
pub(crate) fn do_cast(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) {
    let Some(target_oid) = cast_skill(world, client_id, object_id, skill, target_oid, ctrl, shift)
    else {
        helpers::send_action_failed(world, client_id);
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
        return;
    };
    if skill.operate_type == OperateType::Toggle {
        trigger_toggle(world, object_id, skill, target_oid);
        // A toggle never finishes casting, so `stopCasting`'s
        // `FINISH_CASTING` never comes and the CAST intention is left
        // standing: the interrupted action `PlayerAI.changeIntention` saved
        // for a good skill is never resumed (the player stops attacking), and
        // the next think (the end of a walk) runs `doCast` again. J, fixed:
        // the trigger is the cast's end — `onActionFinishCasting` resumes the
        // saved intention (the port leaves it in place) or, for an offensive
        // toggle (no saved intention) or a saved CAST, goes IDLE.
        let ends_intention = skill.is_bad()
            || matches!(
                world
                    .objects
                    .get_component::<components::combat::Intent>(&object_id),
                Some(components::combat::Intent(
                    crate::model::PlayerIntent::Cast { .. }
                ))
            );
        if ends_intention {
            crate::game_loop::combat::set_player_idle_intention(world, object_id);
        }
        return;
    }
    // Past every reject: this cast is now the player's order — a walk-to-cast
    // still in flight is superseded.
    crate::game_loop::combat::stop_follow(world, object_id);
    if matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id),
        Some(components::combat::Intent(
            crate::model::PlayerIntent::Cast { .. }
        ))
    ) {
        world
            .objects
            .remove_component::<components::combat::Intent>(&object_id);
    }
    start_casting(world, client_id, object_id, skill, target_oid);
    // `SkillCaster._shiftPressed`, for the next-action at the cast's end.
    if let Some(cast) = world
        .objects
        .get_component_mut::<components::combat::Casting>(&object_id)
    {
        cast.0.shift = shift;
    }
}

/// `SkillCaster.run`'s instant-cast short circuit for a toggle: it is never
/// "launched" — no `startCasting` (so no initial MP is taken, no cast bar, no
/// `Casting` component), no `stopCasting` — but goes straight to
/// `triggerCast`, so the effect is live the moment `doCast` lets it through.
/// No `ActionFailed` follows a toggle that went on.
fn trigger_toggle(
    world: &mut World,
    object_id: i32,
    skill: &crate::model::skill::Skill,
    target_oid: i32,
) {
    // `MagicSkillUse` with a 0 cast time — the client plays the toggle's
    // animation without drawing a cast bar. `triggerCast` sends it with no
    // reuse (`new MagicSkillUse(…, 0, 0)`: group -1, delay 0). The `TG`/`AU`
    // variants are `isNotBroadcastable()` and send nothing.
    if !skill.not_broadcastable
        && let (Some(caster), Some(pos), Some((tx, ty, tz, _))) = (
            world.objects.get_component::<Player>(&object_id),
            maybe_position(world, object_id),
            target_state(world, target_oid),
        )
    {
        let pkt = server_packets::magic_skill_use(
            caster,
            &pos,
            (target_oid, tx, ty, tz),
            world
                .objects
                .get_component::<crate::model::components::space::GroundSkillTarget>(&object_id)
                .map(|g| (g.x, g.y, g.z)),
            skill.id,
            skill.level,
            0,
            -1,
            0,
        );
        broadcast::broadcast_including_self(world, object_id, &pkt);
    }
    apply_skill_effects(world, object_id, target_oid, skill);
    // `if (skill.getReuseDelay() > 0) disableSkill(skill,
    // skill.getReuseDelay())`: the raw delay — no reuse stats, no Skill
    // Mastery, no timestamp (so no remaining-time line, nothing saved over
    // a relog, no `SkillCoolTime`).
    if skill.reuse_delay > 0 {
        super::disable_skill(world, object_id, skill, skill.reuse_delay);
    }
}

/// `SkillCaster.castSkill`'s refusals, in Java's order, each with only the
/// packets Java's sends; `None` is the null caster `doCast` answers, `Some`
/// the true aiming target the cast starts at.
fn cast_skill(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
    target_oid: i32,
    ctrl: bool,
    shift: bool,
) -> Option<i32> {
    use server_packets::sm_ids;

    // "Prevent players from attacking before the Olympiad countdown ends" —
    // the 7-argument `castSkill`, ahead of `checkUseConditions`; no packet.
    if olympiad_held_back(world, object_id, target_oid, skill) {
        return None;
    }

    // `checkUseConditions`' opening line: `isSkillDisabled(skill)` (a lock,
    // a stun, a reuse) or `skill.isFlyType() && caster.isMovementDisabled()`
    // — a rooted caster cannot rush. Bare ActionFailed, no message.
    if super::reuse::is_skill_disabled(world, object_id, skill)
        || (skill.fly.is_some()
            && crate::game_loop::abnormal::is_movement_disabled(world, object_id))
    {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    // `ON_CREATURE_SKILL_USE`: `BlockSkill`'s listener terminates the cast.
    if crate::game_loop::skills::effects::skill_use_blocked(world, object_id, skill) {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    // "Check if creature is already casting."
    if world
        .objects
        .has_component::<components::combat::Casting>(&object_id)
    {
        helpers::send_action_failed(world, client_id);
        return None;
    }
    // MP/HP: `getMpConsume(skill) + getMpInitialConsume(skill)` — the consume
    // is rate-scaled, the *initial* consume is not.
    let scaled_mp_consume =
        crate::game_loop::skills::effects::mp_consume_for(world, object_id, skill);
    let v = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)?;
    if v.cur_mp < (skill.mp_initial_consume + scaled_mp_consume) as f64 {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_MP, &[]);
        return None;
    }
    if v.cur_hp <= skill.hp_consume as f64 {
        helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_HP, &[]);
        return None;
    }
    // "Skill mute checks": a magic skill is refused while silenced, a
    // non-magic one while physically muted. Static skills (`magic_type ==
    // 2`) bypass both, as in Java's `!skill.isStatic()` guard.
    if skill.magic_type != 2 {
        let muted = if skill.magic_type == 1 {
            crate::game_loop::abnormal::is_muted(world, object_id)
        } else {
            crate::game_loop::abnormal::is_physical_muted(world, object_id)
        };
        if muted {
            helpers::send_action_failed(world, client_id);
            return None;
        }
    }
    // The weapon gate: a non-GM holding a `useWeaponSkillsOnly` weapon casts
    // only its NORMAL item skills. Java's `getSkills(NORMAL)` is null — no
    // gate — only when the weapon has no `<skills>` at all; one with only
    // typed skills refuses everything. The message alone.
    let rhand = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&object_id)
        .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
        .unwrap_or(0);
    if rhand != 0
        && world.data.item_data.uses_weapon_skills_only(rhand)
        && !world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
        && let Some(weapon) = world.data.item_data.get(rhand)
        && !(weapon.item_skills.is_empty() && weapon.typed_skills.is_empty())
        && !weapon.item_skills.iter().any(|&(id, _)| id == skill.id)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_WEAPON_CANNOT_USE_ANY_OTHER_SKILL_EXCEPT_THE_WEAPON_S_SKILL,
        );
        return None;
    }
    // The reagent gate: the skill's `itemConsumeId × itemConsumeCount` must
    // be in inventory — the message alone. (Java uses a different message for
    // SUMMON-effect skills; that path is G29's.) The consume itself happens
    // at cast start (`start_casting`).
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let have = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&object_id)
            .map(|inv| inv.count_of(skill.item_consume_id))
            .unwrap_or(0);
        if have < skill.item_consume_count as i64 {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THERE_ARE_NOT_ENOUGH_NECESSARY_ITEMS_TO_USE_THE_SKILL,
            );
            return None;
        }
    }
    // The player block: an observer is refused with no packet; then the
    // Olympiad-blocked skill, the Sayune zone, the air ship, fame and clan
    // reputation, each with its message alone. Its reuse check
    // (`S1_IS_NOT_AVAILABLE…`) cannot fire: `isSkillDisabled` above has
    // refused a skill on reuse already. Then the event leg.
    if is_observer(world, object_id)
        || refused_blocked_in_olympiad(world, client_id, object_id, skill)
        || refused_in_sayune_zone(world, client_id, object_id)
        || refused_on_air_ship(world, client_id, object_id, skill)
        || refused_for_fame_or_clan_reputation(world, client_id, object_id, skill)
        || refused_on_event(world, client_id, object_id, skill)
    {
        return None;
    }

    // `skill.getTarget(caster, target, ctrl, shift, false)`: the handler
    // again, silently — a target that died or left the world on the way.
    let (Some(player), Some(caster_pos)) = (
        world.objects.get_component::<Player>(&object_id),
        maybe_position(world, object_id),
    ) else {
        return None;
    };
    let Ok(target_oid) = resolve_cast_target(
        world,
        player,
        &caster_pos,
        Some(target_oid),
        skill,
        ctrl,
        shift,
    ) else {
        return None;
    };
    // "You should not heal/buff monsters without pressing the ctrl button."
    if skill.effect_point > 0
        && !ctrl
        && crate::game_loop::npc::npc_template(world, target_oid).is_some_and(|t| t.is_monster())
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return None;
    }
    // `checkIfInRange(castRange, caster, target, false)`, no packet.
    let out_of_range = skill.cast_range > 0
        && target_oid != object_id
        && !in_cast_range(
            world,
            object_id,
            &caster_pos,
            target_oid,
            skill.cast_range,
            false,
        );
    (!out_of_range).then_some(target_oid)
}

/// Java's `_observerMode`, which covers the Olympiad spectator too.
fn is_observer(world: &World, object_id: i32) -> bool {
    crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
}

/// `checkUseConditions`, right after the air ship gate: fame short of the
/// skill's `famePointConsume` (Java answers with the clan reputation line), or
/// no clan / a clan score short of its `clanRepConsume`. Both are paid at cast
/// start. The message alone; the `ActionFailed` is `doCast`'s.
fn refused_for_fame_or_clan_reputation(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    use server_packets::sm_ids;
    let Some(player) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return false;
    };
    let refusal = if player.fame < skill.fame_point_consume {
        Some(sm_ids::YOU_DON_T_HAVE_ENOUGH_CLAN_REPUTATION_POINTS_TO_DO_THAT)
    } else if skill.clan_rep_consume > 0
        && world
            .clans
            .get(&player.clan_id)
            .is_none_or(|c| c.reputation_score < skill.clan_rep_consume)
    {
        Some(sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW)
    } else {
        None
    };
    let Some(sm) = refusal else {
        return false;
    };
    helpers::send_sm_bare_to_client(world, client_id, sm);
    true
}

/// `castSkill`'s Olympiad gate: nothing hostile starts before the battle
/// does, except on the Olympiad Buffer. No packet of its own.
fn olympiad_held_back(
    world: &World,
    object_id: i32,
    target: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    skill.is_bad()
        && crate::game_loop::olympiad::in_match(world, object_id)
        && crate::game_loop::olympiad::matches::is_held_back(world, object_id)
        && crate::game_loop::npc::npc_id_of(world, target)
            != Some(crate::game_loop::olympiad::stadium::OLYMPIAD_BUFFER)
}

/// `checkUseConditions`: a `blockedInOlympiad` skill is refused throughout a
/// match, with the message alone.
fn refused_blocked_in_olympiad(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    if !skill.blocked_in_olympiad || !crate::game_loop::olympiad::in_match(world, object_id) {
        return false;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        server_packets::sm_ids::YOU_CANNOT_USE_THAT_SKILL_IN_A_OLYMPIAD_MATCH,
    );
    true
}

/// `SkillCaster.checkUseConditions`: "Check if not in AirShip", which lets
/// Refuel Airship through. The message alone; the `ActionFailed` is
/// `doCast`'s.
pub(crate) fn refused_on_air_ship(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    let refuels = skill.effects.iter().any(|e| {
        matches!(
            e,
            crate::model::skill::effects::SkillEffect::RefuelAirship { .. }
        )
    });
    if refuels || !crate::game_loop::space::airships::in_air_ship(world, object_id) {
        return false;
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            server_packets::sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[skill.name_param()],
        ),
    );
    true
}

/// `checkUseConditions`' closing "Events" leg: a player in an event
/// (`isOnEvent()` — the TvT and Ceremony of Chaos participants) may not use a
/// teleport skill, told so in free text; the `ActionFailed` is `doCast`'s.
/// Java's team check on hostile skills below it is commented out.
pub(crate) fn refused_on_event(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill: &crate::model::skill::Skill,
) -> bool {
    if !skill.has_teleport_effect() || !crate::game_loop::events::tvt::is_on_event(world, object_id)
    {
        return false;
    }
    helpers::send_message(
        world,
        client_id,
        &format!("You cannot use {} while attending an event.", skill.name),
    );
    true
}

/// `checkUseConditions`' player block: no skill at all inside a Sayune zone
/// (`isInsideZone(ZoneId.SAYUNE)`), with the message alone.
fn refused_in_sayune_zone(world: &World, client_id: u32, object_id: i32) -> bool {
    if !crate::game_loop::space::sayune::in_sayune_zone(world, object_id) {
        return false;
    }
    helpers::send_sm_bare_to_client(
        world,
        client_id,
        server_packets::sm_ids::YOU_CANNOT_USE_SKILLS_IN_THE_CORRESPONDING_REGION,
    );
    true
}
