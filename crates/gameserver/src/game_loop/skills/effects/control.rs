use super::attribute_mod;
use super::calc_general_trait_bonus;
use super::expire_buffs_where;
use super::player_or_npc_level;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::ai::force_attack_target;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};
use crate::model::formulas;
use crate::model::skill::Skill;
use crate::network::server_packets;
use crate::world::World;

/// `Formulas.calcProbability` against the *effected* creature's level — the
/// shared chance gate on `Confuse` and `RandomizeHate`.
pub(crate) fn confuse_chance_passes(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) -> bool {
    let level = player_or_npc_level(world, target_oid);
    let attribute = attribute_mod(world, caster_oid, target_oid, skill);
    let trait_mod =
        calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    let abnormal_resist = crate::game_loop::stats::basic_property::abnormal_resist(
        world,
        target_oid,
        skill.basic_property,
    );
    let roll = world.roll(100);
    formulas::magic::calc_probability(
        skill.magic_level,
        chance,
        level,
        abnormal_resist,
        attribute,
        trait_mod,
        roll,
    )
}

/// Java's `forEachVisibleObject(effected, Creature.class, …)` plus each
/// handler's own exclusions, then `targetList.get(Rnd.get(size))`.
///
/// `Confuse` excludes only the victim themselves (which the query already
/// does). `RandomizeHate` additionally excludes the caster and any attackable
/// **of the victim's own faction** — "aggro cannot be transfered to a mob of
/// the same faction" — which `exclude_caster_and_clan` selects.
pub(crate) fn random_bystander(
    world: &mut World,
    victim_oid: i32,
    caster_oid: i32,
    exclude_caster_and_clan: bool,
) -> Option<i32> {
    let mut candidates = crate::game_loop::space::visibility::visible_creatures(world, victim_oid);
    if exclude_caster_and_clan {
        candidates.retain(|&oid| oid != caster_oid && !same_npc_faction(world, victim_oid, oid));
    }
    if candidates.is_empty() {
        return None;
    }
    let idx = world.roll(candidates.len() as i32) as usize;
    candidates.get(idx).copied()
}

/// `Distrust.onStart`. A dead, non-monster, chest, raid or raid-minion target
/// answers the caster `INVALID_TARGET`. Otherwise a random living monster
/// within 1100 (3D) that is none of those becomes the forced target.
pub(crate) fn distrust_start(world: &mut World, caster_oid: i32, target_oid: i32) {
    let excluded = |world: &World, oid: i32| {
        npc::npc_template(world, oid)
            .is_none_or(|t| !t.is_monster() || t.type_name == "Chest" || t.is_raid())
            || npc::minions::is_raid_minion(world, oid)
    };
    let dead = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&target_oid)
        .is_none_or(|v| v.dead);
    if dead || excluded(world, target_oid) {
        helpers::send_sm_bare_to_player(world, caster_oid, server_packets::sm_ids::INVALID_TARGET);
        return;
    }
    let Some(origin) = maybe_position(world, target_oid) else {
        return;
    };
    let mut candidates = crate::game_loop::space::visibility::visible_creatures(world, target_oid);
    candidates.retain(|&oid| {
        !excluded(world, oid)
            && maybe_position(world, oid).is_some_and(|p| {
                let (dx, dy, dz) = (
                    f64::from(p.x - origin.x),
                    f64::from(p.y - origin.y),
                    f64::from(p.z - origin.z),
                );
                (dx * dx + dy * dy + dz * dz).sqrt() <= 1100.0
            })
    });
    if candidates.is_empty() {
        return;
    }
    let forced = candidates[world.roll(candidates.len() as i32) as usize];
    world.objects.add_components(
        &target_oid,
        crate::model::components::combat::DistrustTarget(forced),
    );
}

/// `AirBind.continuousInstant`: the first bind on a creature marks it and
/// offers the Heavy Hit chain skill for 5 seconds; a bind landing while it is
/// marked offers nothing.
pub(crate) fn air_bind_start(world: &mut World, effected: i32) {
    use crate::model::components::combat::AirBound;
    if world.objects.has_component::<AirBound>(&effected) {
        return;
    }
    world.objects.add_components(&effected, AirBound);
    crate::game_loop::skills::alter::offer_chain_skill(
        world,
        effected,
        crate::game_loop::skills::alter::air_bind_chain_skill,
        5,
    );
}

/// `Distrust.onExit`: a living monster gets a fresh `AttackableAI` (no forced
/// target), drops its target, walks, and goes ACTIVE.
pub(crate) fn distrust_exit(world: &mut World, npc_oid: i32) {
    let alive = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead);
    if !crate::game_loop::combat::is_npc_oid(npc_oid) || !alive {
        return;
    }
    world
        .objects
        .remove_component::<crate::model::components::combat::DistrustTarget>(&npc_oid);
    // `monster.setTarget(null)` — `Attackable.setTarget(null)` — then
    // `setWalking()` and `setIntention(ACTIVE)`.
    npc::ai::hate::clear_target(world, npc_oid);
    npc::ai::set_active(world, npc_oid);
}

/// Java `cha.isAttackable() && cha.asAttackable().isInMyClan(effectedMob)` —
/// `cha`'s template `isClan(effectedMob's clans)`, so an `ALL` bystander
/// counts as a faction-mate and a non-attackable one never does. A player is
/// never in an NPC's faction.
fn same_npc_faction(world: &World, victim_oid: i32, cha_oid: i32) -> bool {
    match (
        npc::npc_template(world, victim_oid),
        npc::npc_template(world, cha_oid),
    ) {
        (Some(victim), Some(cha)) => cha.is_attackable_class() && cha.is_clan(&victim.clans),
        _ => false,
    }
}

/// `effected.setTarget(target)` + `setIntention(AI_INTENTION_ATTACK, target)`,
/// in the two shapes this port has: hate for an NPC; for a player the target
/// swap and then the attack intention (`PlayerAI.onIntentionAttack`, no click
/// gates), so a confused player swings at whoever they were turned on.
pub(crate) fn retarget_onto(world: &mut World, victim_oid: i32, new_target_oid: i32) {
    if crate::game_loop::combat::is_npc_oid(victim_oid) {
        force_attack_target(world, victim_oid, new_target_oid);
    } else if let Some(client_id) = helpers::client_for_player(world, victim_oid) {
        crate::game_loop::combat::target::set_target(
            world,
            client_id,
            victim_oid,
            Some(new_target_oid),
        );
        if crate::game_loop::combat::target::current(world, victim_oid) == Some(new_target_oid) {
            crate::game_loop::combat::resume_attack_intent(world, victim_oid, new_target_oid);
        }
    }
}

/// `Creature.reduceCurrentHp`'s fake-death branch: any real damage taken while
/// playing dead ends the act (`stopFakeDeath(true)` — note the `true`, which
/// *removes the effect*, not just the pose). Finds whichever active buff
/// carries the `FAKE_DEATH` flag and expires it, which routes through
/// `handle_buff_expire` → [`stop_fake_death`] for the client-side stand-up.
pub(crate) fn break_fake_death_on_damage(world: &mut World, object_id: i32) {
    use crate::model::skill::effect_flag;
    if crate::game_loop::skills::abnormal::flags_of(world, object_id) & effect_flag::FAKE_DEATH == 0
    {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.effect_flags & effect_flag::FAKE_DEATH != 0
    });
}

/// Java `EffectList.stopEffectsOnDamage()` — drop every live buff whose skill
/// declares `<removedOnDamage>`, called from `CreatureStatus.reduceHp` /
/// `PlayerStatus.reduceHp` the moment the holder takes a hit.
///
/// This is what wakes a slept character: `Sleep` (1069, 1072, 1394, the mob
/// casts 4046/4185/4201/4660-4662, …) applies `BlockActions`, and the tag is
/// the *only* thing that takes it back off before the timer. Same tag breaks
/// `Hide` (922) and `Force Meditation` (441).
///
/// Java reads the flag off the `BuffInfo`'s skill (`info.getSkill()
/// .isRemovedOnDamage()`) rather than off a cached copy, so the buff's
/// `(skill_id, skill_level)` is resolved back through the skill table here for
/// the same reason — nothing to keep in sync, and buffs restored from the DB on
/// relog behave identically to freshly-cast ones.
pub(crate) fn stop_effects_on_damage(world: &mut World, object_id: i32) {
    expire_buffs_where(world, object_id, |world, buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, buff.skill_level)
            .is_some_and(|s| s.removed_on_damage)
    });
}

/// Java `EffectList.stopEffectsOnAction()` — drop every live buff whose skill
/// declares `<removedOnAnyActionExceptMove>`. Called where Java calls it: a
/// swing (`Creature.doAutoAttack`) and a cast start that is not
/// `withoutAction` (`SkillCaster.startCasting`). Walking keeps them.
pub(crate) fn stop_effects_on_action(world: &mut World, object_id: i32) {
    expire_buffs_where(world, object_id, |world, buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, buff.skill_level)
            .is_some_and(|s| s.removed_on_any_action_except_move)
    });
}

/// How far one fear shove throws the victim — Java `Fear.FEAR_RANGE`.
const FEAR_RANGE: f64 = 500.0;

/// `Fear.canStart` — who can be feared at all. Raid bosses are immune (the
/// same `isRaid()` bail `Mute` has), and on the NPC side only the `Attackable`
/// subtree qualifies, minus the siege-defence family: a fear must not scatter
/// stationed defenders off a castle wall or push a siege golem around.
/// A player is always fearable. Java's `isSummon()` leg folds into the same
/// case, and servitors landed with G29 — so nothing is missing here; the two
/// legs are simply one branch in this port.
pub(crate) fn fear_can_start(world: &World, target_oid: i32) -> bool {
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&target_oid)
    else {
        return true;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    if t.is_raid() {
        return false;
    }
    // Java's `isSummon()` leg: a pet/servitor is fearable like a player. (In
    // this port a summon is an NPC entity, so it reaches the NPC branch below —
    // which its non-Attackable "Servitor" type would otherwise reject.)
    if world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&target_oid)
        || world
            .objects
            .has_component::<crate::model::components::summons::PetOf>(&target_oid)
    {
        return true;
    }
    t.is_attackable_class()
        && !matches!(
            t.type_name.as_str(),
            "Defender" | "FortCommander" | "SiegeFlag"
        )
        && t.race != Some(crate::enums::Race::SiegeWeapon as i32)
}

/// `Fear.fearAction` — one shove: pick a flight direction, project
/// [`FEAR_RANGE`] units along it, clamp the destination to walkable geodata and
/// walk there.
///
/// The direction is `Util.calculateAngleFrom(effector, effected)` on the first
/// shove — the angle *from the caster to the victim*, so the victim runs
/// directly away — and the victim's own heading (`convertHeadingToDegree`) on
/// every later tick, which keeps them fleeing the way they were first thrown
/// rather than re-deriving a bearing from a caster who may be dead or gone.
/// Java's `toRadians(atan2-in-degrees)` round-trip collapses to the raw
/// `atan2`, so the first case is computed directly in radians here.
pub(crate) fn fear_action(world: &mut World, effector: Option<i32>, effected: i32) {
    let client_id = helpers::client_for_player(world, effected);
    // `Creature.moveToLocation`'s own bail — a rooted or stunned victim can't
    // be driven anywhere, though the fear's timer keeps running. A player's
    // `PlayerAI.onIntentionMoveTo` answers those itself (below).
    if client_id.is_none()
        && (crate::game_loop::skills::abnormal::is_movement_disabled(world, effected)
            || crate::game_loop::skills::abnormal::is_blocked_from_actions(world, effected))
    {
        return;
    }
    let Some(pos) = maybe_position(world, effected) else {
        return;
    };
    let radians = match effector.and_then(|e| maybe_position(world, e)) {
        Some(src) => ((pos.y - src.y) as f64).atan2((pos.x - src.x) as f64),
        // `Util.convertHeadingToDegree`: heading / 182.044444444, in degrees.
        None => (pos.heading as f64 / 182.044_444_444).to_radians(),
    };
    let dest_x = (pos.x as f64 + FEAR_RANGE * radians.cos()) as i32;
    let dest_y = (pos.y as f64 + FEAR_RANGE * radians.sin()) as i32;
    // Java projects at the victim's *own* z and lets geodata correct it.
    let (vx, vy, vz) = world
        .geo_of(effected)
        .get_valid_location(pos.x, pos.y, pos.z, dest_x, dest_y, pos.z);

    // `getAI().setIntention(AI_INTENTION_MOVE_TO, destination)` — the player and
    // NPC halves of Java's shared `Creature.moveToLocation` (each already does
    // its own geodata/pathfinding pass on top of the clamp above). A player
    // goes through `onIntentionMoveTo`: sitting, or stunned, mid-cast or
    // mid-swing, it gets `ActionFailed` (the move saved when busy); rooted,
    // `moveTo`'s `ActionFailed`.
    if let Some(client_id) = client_id {
        crate::game_loop::space::position::on_intention_move_to(
            world,
            client_id,
            effected,
            (vx, vy, vz),
        );
    } else {
        crate::game_loop::npc::ai::set_move_to_intention(world, effected, vx, vy, vz);
    }
}

/// `BuffInfo.initializeEffects` → each landed effect's `canStart` and
/// `onStart`, in XML order, for a buff `EffectList.add` has just accepted.
/// Both success tails of [`super::apply_continuous_effects`] call it once the
/// buff is on the effected, so a resisted, debuff-blocked or out-stacked skill
/// starts nothing (Java adds no `BuffInfo`, so no `onStart` fires), and a buff
/// restored at login or stolen by `StealAbnormal` starts again, as Java's
/// `applyEffects` does there. The `continuousInstant` half (`AirBind`,
/// `Disarmor`, the knock-down) runs earlier, ahead of the stacking check.
/// `Passive.onStart` on an attackable: `setTarget(null)`, `setWalking()`,
/// `setIntention(ACTIVE)` — `onIntentionActive` stops the movement when the
/// intention changes.
fn passive_start(world: &mut World, npc_oid: i32) {
    let was_active = world
        .objects
        .get_component::<crate::model::npc::NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention == crate::model::npc::NpcIntention::Active);
    // `Attackable.setTarget(null)`: the target's aggro entry goes, and an
    // emptied list means the −25 calm window.
    npc::ai::hate::clear_target(world, npc_oid);
    npc::ai::set_active(world, npc_oid);
    if !was_active {
        npc::ai::stop_npc(world, npc_oid);
    }
}

pub(crate) fn start_effects(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use crate::model::punishment::PunishmentType;
    use crate::model::skill::effects::SkillEffect;
    let is_player = world
        .objects
        .has_component::<crate::model::Player>(&target_oid);
    for effect in &skill.effects {
        match effect {
            SkillEffect::BlockActions { .. } => apply_block_actions_interrupt(world, target_oid),
            SkillEffect::Root => root_start(world, target_oid),
            // `Mute.onStart` drops the cast the target was mid-way through.
            // **Raid bosses are immune** (`isRaid()` bail), which is what stops
            // a single silence from neutering a raid. Java's `abortCast()` →
            // `stopCasting(true)` sends `MagicSkillCanceled`.
            SkillEffect::Mute => {
                if !npc::is_raid_npc(world, target_oid) {
                    crate::game_loop::skills::cast::abort_all_skill_casters(world, target_oid);
                }
            }
            // `PhysicalDamageMute.onStart`: the swing in flight, raid or not.
            // `PhysicalMute.onStart` only notifies the AI.
            SkillEffect::PhysicalDamageMute => {
                crate::game_loop::combat::abort_attack(world, target_oid)
            }
            // `Fear.onStart` — the first shove, directly away from the caster.
            // The repeats come off the tick chain.
            SkillEffect::Fear { .. } if fear_can_start(world, target_oid) => {
                fear_action(world, Some(caster_oid), target_oid);
            }
            SkillEffect::FakeDeath { .. } => fake_death(world, target_oid),
            // `Passive.onStart`: besides the `PASSIVE` flag the gates read, an
            // attackable that is no raid drops its target, walks and goes
            // `ACTIVE` (which stops it where it stands). Its hate list stays,
            // so the next `thinkActive` may pick the most hated again.
            SkillEffect::Passive
                if !is_player
                    && !npc::is_raid_npc(world, target_oid)
                    && world
                        .objects
                        .get_component::<crate::model::npc::Npc>(&target_oid)
                        .is_some_and(|n| n.attackable(&world.data)) =>
            {
                passive_start(world, target_oid);
            }
            SkillEffect::Betray => super::summoning::betray(world, caster_oid, target_oid),
            // `Transformation.onStart` — the state half of `//transform`; the
            // landed buff's `UserInfo` and the transform extras follow in the
            // tail. The cast-time gate already refuses a second transform.
            // `canStart`: not on a door.
            SkillEffect::Transform { transformation_id }
                if !world
                    .objects
                    .has_component::<crate::model::door::Door>(&target_oid) =>
            {
                crate::game_loop::admin::transforms::apply_transform_state(
                    world,
                    target_oid,
                    *transformation_id,
                    true,
                );
            }
            // `ChangeBody.onStart`: one `Rnd.get(100)`, the first row with
            // `min <= roll < max`, and `transform(id, false)` — no transform
            // skills. Any creature but a door (`canStart`; round 25: NPCs).
            SkillEffect::ChangeBody { templates }
                if !world
                    .objects
                    .has_component::<crate::model::door::Door>(&target_oid) =>
            {
                let roll = world.roll(100);
                if let Some(&(id, ..)) = templates
                    .iter()
                    .find(|&&(_, min, max)| max > roll && roll >= min)
                {
                    crate::game_loop::admin::transforms::apply_transform_state(
                        world, target_oid, id, false,
                    );
                }
            }
            // The bot-report punishments, players only (`canStart`), each under
            // its handler's reason text.
            SkillEffect::BlockChat if is_player => super::start_bot_report_punishment(
                world,
                target_oid,
                PunishmentType::ChatBan,
                "Chat banned bot report",
            ),
            SkillEffect::BlockParty if is_player => super::start_bot_report_punishment(
                world,
                target_oid,
                PunishmentType::PartyBan,
                "Party banned by bot report",
            ),
            // Java turns only *two* of the blocked ids into punishments; the
            // rest are enforced by `checkCondition` at the action's own call
            // site (trade, `-2`).
            SkillEffect::BlockAction { blocked_actions } if is_player => {
                use crate::game_loop::moderation::bot_report;
                for (id, ptype) in [
                    (bot_report::PARTY_ACTION_BLOCK_ID, PunishmentType::PartyBan),
                    (bot_report::CHAT_BLOCK_ID, PunishmentType::ChatBan),
                ] {
                    if blocked_actions.contains(&id) {
                        super::start_bot_report_punishment(
                            world,
                            target_oid,
                            ptype,
                            "block action debuff",
                        );
                    }
                }
            }
            // `Flag.onStart` → `updatePvPFlag(1)`, players only (`canStart`):
            // the reported character can be attacked freely while it is up.
            SkillEffect::PvpFlag if is_player => {
                crate::game_loop::combat::pvp::update_pvp_flag(world, target_oid, 1);
            }
            SkillEffect::DisableTargeting => disable_targeting_start(world, target_oid),
            SkillEffect::Untargetable if is_player => untargetable_start(world, target_oid),
            SkillEffect::AbnormalShield { times } => world.objects.add_components(
                &target_oid,
                crate::model::components::combat::AbnormalShieldBlocks(*times),
            ),
            SkillEffect::Distrust => distrust_start(world, caster_oid, target_oid),
            SkillEffect::Compelling => compelling_start(world, caster_oid, target_oid),
            SkillEffect::DisableSkill { skill_ids } => {
                crate::game_loop::skills::cast::disable_known_skills(world, target_oid, skill_ids);
            }
            SkillEffect::Hide => hide_start(world, target_oid),
            SkillEffect::ReplaceSkillBySkill { .. } => {
                crate::game_loop::skills::replace::start(world, target_oid, effect);
            }
            // `TargetMe.onStart`: only a landed taunt turns and locks the
            // victim, so a resisted one leaves no lock that no expiry clears.
            SkillEffect::TargetMe => {
                super::aggro::target_me(world, caster_oid, target_oid, skill, None);
            }
            _ => {}
        }
    }
}

/// `Formulas.calcEffectSuccess` / `calcMagicAffected`: a debuff aimed at a
/// creature with `AbnormalShield` blocks left spends one and is resisted.
pub(crate) fn consume_abnormal_shield(world: &mut World, target_oid: i32) -> bool {
    match world
        .objects
        .get_component_mut::<crate::model::components::combat::AbnormalShieldBlocks>(&target_oid)
    {
        Some(blocks) if blocks.0 > 0 => {
            blocks.0 -= 1;
            true
        }
        _ => false,
    }
}

/// `Root.onStart`: a raid boss keeps walking (`isRaid()` bail); anyone else
/// stops where it stands (`stopMove(null)` and its `StopMove`). The `ROOTED`
/// flag then refuses every new move. A cast in flight carries on.
fn root_start(world: &mut World, target_oid: i32) {
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    position::stop_movement(world, target_oid);
}

/// `DisableTargeting.onStart`: the bearer lets go of its target and stops —
/// `setTarget(null)`, `abortAttack()`, `abortCast()` (whose `canAbortCast`
/// gate is "no target", so with the target gone the cast stops whatever its
/// phase) and `setIntention(IDLE)`.
fn disable_targeting_start(world: &mut World, target_oid: i32) {
    crate::game_loop::combat::target::drop_target_notify(world, target_oid);
    // An NPC bearer: `Attackable.setTarget(null)`.
    if world
        .objects
        .has_component::<crate::model::npc::NpcAi>(&target_oid)
    {
        npc::ai::hate::clear_target(world, target_oid);
    }
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&target_oid);
    crate::game_loop::combat::abort_attack(world, target_oid);
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, target_oid);
}

/// `Untargetable.onStart`: every creature that has the bearer selected lets
/// go (`setTarget(null)`), players with their `TargetUnselected`.
fn untargetable_start(world: &mut World, target_oid: i32) {
    crate::game_loop::combat::target::release_target_holders(world, target_oid);
    // An NPC holder runs `Attackable.setTarget(null)`: the bearer's aggro
    // entry goes with it.
    npc::ai::hate::release_npc_target_holders(world, target_oid);
}

/// `BlockActions.onStart` — `startParalyze()` plus `abortAllSkillCasters()`
/// on the freshly-stunned victim: a skill that lands `BLOCK_ACTIONS`
/// interrupts whatever the target was doing, rather than only preventing the
/// *next* action. Without this a stun landing mid-cast would let the cast
/// finish.
///
/// The abort goes through [`crate::game_loop::skills::cast::abort_all_skill_casters`], i.e. Java's
/// `stopCasting(true)` — an *aborted* stop, which broadcasts
/// `MagicSkillCanceled`. Dropping the cast quietly is not enough: that packet is
/// what stops the cast animation client-side, so a silent stop leaves a slept
/// mob (or player) visibly finishing its channel — and its skill FX playing —
/// for the rest of the client-side cast time after the sleep already landed.
///
/// **A raid boss is never interrupted.** The buff still lands and its
/// `BLOCK_ACTIONS` flag still counts — `onStart` is the only thing Java skips —
/// so a stun on a raid still gates its *next* action while leaving the cast
/// and the swing already in flight alone. `isRaid()` is the RaidBoss/GrandBoss
/// subtree only — a raid *minion* is interrupted like any other monster.
fn apply_block_actions_interrupt(world: &mut World, target_oid: i32) {
    if npc::is_raid_npc(world, target_oid) {
        return;
    }
    // Order matters: abort the cast *first*. `stop_casting` resumes the move
    // the cast interrupted (`start_casting` stashes it), so clearing movement
    // before the cast would see it immediately restored — the victim would keep
    // walking while stunned.
    crate::game_loop::skills::cast::abort_all_skill_casters(world, target_oid);
    start_paralyze(world, target_oid);
}

/// `BlockActions.onExit` for a summon: when whoever stunned it is still
/// alive it strikes back (`doAutoAttack(effector)`) — unless that was a
/// playable and the owner is not flagged, when it only gets its AI back
/// (`disableCoreAI(false)`, which the port's summon AI never turned off).
/// `effector` is the expiring `BuffInfo`'s caster.
pub(crate) fn block_actions_summon_exit(world: &mut World, summon_oid: i32, effector: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, summon_oid) else {
        return;
    };
    let effector_alive = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&effector)
        .is_some_and(|v| !v.dead);
    let owner_flagged = crate::game_loop::combat::pvp::flag_of(world, owner) != 0;
    if effector == summon_oid
        || !effector_alive
        || (helpers::is_playable(world, effector) && !owner_flagged)
    {
        return;
    }
    crate::game_loop::servitor::summon_attack(world, summon_oid, effector);
}

/// `Creature.startParalyze`: `abortAttack()`, `abortCast()`, `stopMove(null)`
/// — the swing in flight never lands and the creature stops where it stands,
/// with its `StopMove` — then `notifyAction(BLOCKED)`, whose
/// `onActionBlocked` drops the attack stance. No raid gate of its own:
/// `KnockBack.continuousInstant` paralyzes a raid boss too, though the throw
/// itself spares it.
pub(crate) fn start_paralyze(world: &mut World, target_oid: i32) {
    // The cast before the movement, for the same stashed-move reason as above.
    crate::game_loop::skills::cast::abort_cast(world, target_oid);
    crate::game_loop::combat::abort_attack(world, target_oid);
    position::stop_movement(world, target_oid);
    crate::game_loop::combat::on_action_blocked(world, target_oid);
}

/// `target.isCastingNow(s -> s.getSkill().getAbnormalResists().contains(
/// skill.getAbnormalType()))` — is the target part-way through a cast that
/// declares immunity to this abnormal type?
///
/// Empty `abnormal_type` never matches: Java compares against an
/// `AbnormalType` enum whose `NONE` is not in any resist list.
pub(crate) fn casting_resists_abnormal(
    world: &World,
    target_oid: i32,
    abnormal_type: &str,
) -> bool {
    if abnormal_type.is_empty() {
        return false;
    }
    let Some(casting) = world
        .objects
        .get_component::<crate::model::components::combat::Casting>(&target_oid)
    else {
        return false;
    };
    world
        .data
        .skill_data
        .get(casting.0.skill_id, casting.0.skill_level)
        .is_some_and(|s| {
            s.abnormal_resists
                .iter()
                .any(|t| t.eq_ignore_ascii_case(abnormal_type))
        })
}

/// The siege Headquarters NPC `Bluff` names: it must not rotate.
const SIEGE_HEADQUARTERS_NPC: i32 = 35062;

/// `Bluff.instant` — spin the target to face the caster's heading. Raid
/// bosses, their minions and the siege Headquarters (35062) are immune; the
/// pair of rotation packets is what the client animates, and the server-side
/// heading change is what makes a subsequent Backstab land.
pub(crate) fn bluff(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    // `instant`'s bail, after `calcSuccess`: the siege Headquarters (35062),
    // raid bosses and their minions. Java's `isRaidMinion()` is
    // `Monster.onSpawn`'s `setIsRaidMinion(_master.isRaid())` — a minion
    // inherits its master's raid immunity. The port tracks the link as
    // `MinionOf`, so ask the master's template.
    if npc::npc_id_of(world, target_oid) == Some(SIEGE_HEADQUARTERS_NPC)
        || npc::is_raid_npc(world, target_oid)
        || crate::game_loop::npc::minions::is_raid_minion(world, target_oid)
    {
        return;
    }
    let Some(caster_heading) = world
        .objects
        .get_component::<crate::model::components::space::Position>(&caster_oid)
        .map(|p| p.heading)
    else {
        return;
    };
    let target_heading = world
        .objects
        .get_component::<crate::model::components::space::Position>(&target_oid)
        .map(|p| p.heading)
        .unwrap_or(0);
    for pkt in [
        server_packets::start_rotation(target_oid, target_heading, 1, 65535),
        server_packets::stop_rotation(target_oid, caster_heading, 65535),
    ] {
        broadcast::broadcast_from(world, target_oid, &pkt);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&target_oid)
    {
        p.heading = caster_heading;
    }
}

/// `FakeDeath.onStart` → `Creature.startFakeDeath()`: drop whatever you were
/// doing and hit the deck. `isAlikeDead()` then covers the rest (no aggro, no
/// being targeted), and the client is told with
/// `ChangeWaitType(WT_START_FAKEDEATH)`.
///
/// Java's `FAKE_DEATH_UNTARGET` block clears the fake-dead player off every
/// creature around that has it as its target — a monster with it the
/// player's aggro entry (`Attackable.setTarget(null)`). The key reads
/// **False** on this dist's `Player.ini` (its trailing space).
pub(crate) fn fake_death(world: &mut World, target_oid: i32) {
    // Players only — Java's `startFakeDeath` returns immediately for anything
    // else.
    if helpers::client_for_player(world, target_oid).is_none() {
        return;
    }
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&target_oid);
    world
        .objects
        .remove_component::<crate::model::components::combat::MoveToIntent>(&target_oid);
    // `onActionFakeDeath`: `setTarget(null)`, `setCastTarget(null)`.
    world
        .objects
        .remove_component::<crate::model::components::combat::AiTarget>(&target_oid);
    world
        .objects
        .remove_component::<crate::model::components::combat::CastTargetLastSeen>(&target_oid);
    // `abortAttack()`, `abortCast()`, `stopMove(null)` — `startParalyze`'s
    // three: you cannot play dead and still land the swing or the cast you
    // were mid-way through, and you stop where you fall.
    start_paralyze(world, target_oid);
    crate::game_loop::character::sit_stand::broadcast_wait_type(
        world,
        target_oid,
        server_packets::wait_type::START_FAKEDEATH,
    );
    if world.cfg.character.fake_death_untarget
        && let Some(region) = crate::game_loop::space::position::region_cell_of(world, target_oid)
    {
        crate::game_loop::combat::target::release_target_holders_around(world, target_oid, region);
        npc::ai::hate::release_npc_target_holders(world, target_oid);
    }
}

/// `SkillTurning.instant` — Spell Turning (1412). Offensive despite the name:
/// it breaks the *target's* cast. Java bails on a self-cast and on raid
/// bosses, and rolls `Rnd.get(100) < chance` unless `staticChance`, which
/// routes through `calcProbability` (level-aware) instead. No dist skill sets
/// `staticChance`.
pub(crate) fn skill_turning(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
    static_chance: bool,
) {
    let is_raid = npc::is_raid_npc(world, target_oid);
    if caster_oid == target_oid || is_raid {
        return;
    }
    let passes = if static_chance {
        confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
    } else {
        world.roll(100) < chance
    };
    if passes {
        crate::game_loop::skills::cast::break_cast(world, target_oid);
    }
}

/// `Formulas.calcStunBreak` + `Creature.stopStunning` — a hit has a 1-in-14
/// chance to shake off a stun (`BreakStun`, **True** on this dist and `false`
/// in Java's own default, so the dist opts *into* it).
///
/// Java's removal is narrower than "every BLOCK_ACTIONS effect": it needs a
/// `STUN` whose `info.getTime() <= info.getSkill().getAbnormalTime()` — a stun
/// doubled by a Skill Mastery proc is spared until it has burned back down to
/// the normal length — and then takes every `STUN`.
///
/// Sleep and paralyze also carry `BLOCK_ACTIONS` and are deliberately **not**
/// removed — only `STUN` is, which is why this filters on the abnormal type
/// rather than the flag. `stopStunning`'s `notifyAction(THINK)` for an NPC is
/// the AI's next tick.
pub(crate) fn try_break_stun(world: &mut World, object_id: i32) {
    if !world.cfg.character.alt_game_stun_break {
        return;
    }
    if crate::game_loop::skills::abnormal::flags_of(world, object_id)
        & crate::model::skill::effect_flag::BLOCK_ACTIONS
        == 0
    {
        return;
    }
    // `Rnd.get(14) == 0`.
    if world.roll(14) != 0 {
        return;
    }
    let now = world.tick;
    let breakable = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&object_id)
        .is_some_and(|b| {
            b.0.iter().any(|buff| {
                buff.abnormal_type.eq_ignore_ascii_case("STUN")
                    && (buff.expires_at_tick == u64::MAX
                        || world
                            .data
                            .skill_data
                            .get(buff.skill_id, buff.skill_level)
                            .is_some_and(|skill| {
                                // `getTime()`: the abnormal time less the whole
                                // seconds elapsed, i.e. the remaining seconds
                                // rounded up.
                                let left = buff
                                    .expires_at_tick
                                    .saturating_sub(now)
                                    .div_ceil(crate::model::ticks::ms_to_ticks(1000u64));
                                left <= skill.abnormal_time.max(0) as u64
                            }))
            })
        });
    if !breakable {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.abnormal_type.eq_ignore_ascii_case("STUN")
    });
}

/// `Formulas.calcRealTargetBreak` + `stopEffects(AbnormalType.REAL_TARGET)`:
/// every non-DoT hit rolls `Rnd.get(100) <= 3` and, on success, strips any
/// Real Target mark.
pub(crate) fn try_break_real_target(world: &mut World, object_id: i32) {
    if world.roll(100) > 3 {
        return;
    }
    expire_buffs_where(world, object_id, |_, buff| {
        buff.abnormal_type.eq_ignore_ascii_case("REAL_TARGET")
    });
}

/// The shared tail of `KnockBack.knockBack` and `Blink.instant`:
/// `setIntention(AI_INTENTION_IDLE)`, then [`fly_to`].
pub(crate) fn fly_creature_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&object_id);
    fly_to(world, object_id, dest, fly_type, timing);
}

/// A `FlyToLocation` broadcast, `setXYZ`, a `ValidateLocation` broadcast and
/// `revalidateZone(true)`.
fn fly_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    position::slide_to_timed(world, object_id, dest, fly_type, timing);
    if let Some(at) = maybe_position(world, object_id) {
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::validate_location(object_id, at.x, at.y, at.z, at.heading),
        );
    }
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
}

/// `KnockBack.knockBack` — throw `effected` `distance` straight away from
/// `effector`, stopping at the last walkable point. Raids, non-attackable
/// ("town") NPCs, immobilized and invulnerable creatures are never moved. A
/// knock-down also turns the victim to face whoever floored them.
///
/// Java's `ACTIVE_KNOCKBACKS` keeps one throw at a time. A knock-down holds
/// its victim until the debuff ends (the caller's `knocked_down` check, and
/// [`held_by_knock_down`] for a push). Salvation never releases an instant
/// push's entry, since only `onExit` removes it and instant effects never
/// exit; F24 releases it after `max(300, delay + animationSpeed + 200)` ms,
/// as the Essence handler does.
pub(crate) fn knock_back(
    world: &mut World,
    effector_oid: i32,
    effected_oid: i32,
    distance: i32,
    knock_down: bool,
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    use crate::model::components::combat::KnockbackLock;
    if world
        .objects
        .get_component::<KnockbackLock>(&effected_oid)
        .is_some_and(|l| l.until_tick > world.tick)
        || (!knock_down && held_by_knock_down(world, effected_oid))
    {
        return;
    }
    if raid_or_town_npc(world, effected_oid)
        || world
            .objects
            .has_component::<crate::model::components::combat::Immobilized>(&effected_oid)
        || crate::game_loop::combat::damage_message::is_invul(world, effected_oid)
    {
        return;
    }
    let (Some(from), Some(at)) = (
        maybe_position(world, effector_oid),
        maybe_position(world, effected_oid),
    ) else {
        return;
    };
    // `Util.calculateAngleFrom(effector, effected)` — the bearing the victim
    // lies on, which is the direction they are thrown.
    let radians = ((at.y - from.y) as f64).atan2((at.x - from.x) as f64);
    let x = (at.x as f64 + distance as f64 * radians.cos()) as i32;
    let y = (at.y as f64 + distance as f64 * radians.sin()) as i32;
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, at.z);
    if knock_down {
        // `setHeading(Util.calculateHeadingFrom(effected, effector))`.
        let heading = crate::model::movement::calculate_heading(
            (from.x - at.x) as f64,
            (from.y - at.y) as f64,
        );
        position::set_position_heading(world, effected_oid, (at.x, at.y, at.z), heading);
    }
    fly_creature_to(world, effected_oid, dest, fly_type, timing);
    crate::game_loop::skills::alter::offer_chain_skill(
        world,
        effected_oid,
        crate::game_loop::skills::alter::knock_back_chain_skill,
        3,
    );
    if !knock_down {
        let unlock_ms = (timing.delay + timing.animation_speed + 200).max(300);
        world.objects.add_components(
            &effected_oid,
            KnockbackLock {
                until_tick: world.tick + crate::model::ticks::ms_to_ticks(unlock_ms),
            },
        );
    }
}

/// `FlyAway.instant`: throw `effected` to the sum of both collision radii
/// and `radius` from `effector`, along the line from the effector through
/// it, and land it with [`fly_to`] (`THROW_UP`, no timing). No raid, immobile
/// or invul gate, and the effected's intention is left alone.
///
/// F31: an effected on the effector's own x/y makes Java's direction `0/0`;
/// `(int) NaN` is 0, so it is thrown toward (0, 0) as far as geodata lets it.
/// The port leaves it where it stands.
pub(crate) fn fly_away(world: &mut World, effector_oid: i32, effected_oid: i32, radius: i32) {
    let (Some(from), Some(at)) = (
        maybe_position(world, effector_oid),
        maybe_position(world, effected_oid),
    ) else {
        return;
    };
    let (dx, dy) = (f64::from(from.x - at.x), f64::from(from.y - at.y));
    let distance = (dx * dx + dy * dy).sqrt();
    if distance == 0.0 {
        return;
    }
    let collision = |oid: i32| {
        crate::game_loop::combat::combatant(world, oid).map_or(0.0, |c| c.collision_radius)
    };
    let n_radius = collision(effector_oid) + collision(effected_oid) + f64::from(radius);
    let x = (f64::from(from.x) - n_radius * (dx / distance)) as i32;
    let y = (f64::from(from.y) - n_radius * (dy / distance)) as i32;
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, from.z);
    fly_to(
        world,
        effected_oid,
        dest,
        crate::enums::FlyType::ThrowUp,
        crate::model::skill::effects::FlyTiming::default(),
    );
}

/// `effected.isRaid() || (effected.isNpc() && !effected.isAttackable())`:
/// the creatures `KnockBack` and `PullBack` never move. A servitor or pet is
/// a `Playable` in Java, not an `Npc`.
fn raid_or_town_npc(world: &World, oid: i32) -> bool {
    let is_summon = world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&oid)
        || world
            .objects
            .has_component::<crate::model::components::summons::PetOf>(&oid);
    npc::is_raid_npc(world, oid)
        || (!is_summon && npc::npc_template(world, oid).is_some_and(|t| !t.is_attackable_class()))
}

/// `PullBack.instant` — drag `effected` onto `effector` when geo lets it walk
/// there: `setXYZ` at the effector's x/y and the geo height under its z + 20.
/// Unlike `KnockBack` it leaves the victim's intention alone, and its
/// `ValidateLocation` skips the victim itself. Java's `FlyToLocation` names
/// the effector's own z as the destination; the packet here carries the
/// landing z, which differs only by the geo snap.
pub(crate) fn pull_back(
    world: &mut World,
    effector_oid: i32,
    effected_oid: i32,
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    if raid_or_town_npc(world, effected_oid)
        || crate::game_loop::skills::abnormal::is_debuff_blocked(world, effected_oid)
    {
        return;
    }
    let (Some(to), Some(at)) = (
        maybe_position(world, effector_oid),
        maybe_position(world, effected_oid),
    ) else {
        return;
    };
    if !world
        .geo_of(effected_oid)
        .can_move_to_target(at.x, at.y, at.z, to.x, to.y, to.z)
    {
        return;
    }
    let dest = (to.x, to.y, world.geo.get_height(to.x, to.y, to.z + 20));
    position::slide_to_timed(world, effected_oid, dest, fly_type, timing);
    if let Some(at) = maybe_position(world, effected_oid) {
        broadcast::broadcast_to_others(
            world,
            effected_oid,
            &server_packets::validate_location(effected_oid, at.x, at.y, at.z, at.heading),
        );
    }
    crate::game_loop::space::zones::revalidate_zone(world, effected_oid, true);
}

/// Whether a landed knock-down debuff holds the creature (Java's
/// `ACTIVE_KNOCKBACKS` entry for it, cleared by the debuff's `onExit`).
pub(crate) fn held_by_knock_down(world: &World, oid: i32) -> bool {
    super::buffs_snapshot(world, oid, |b| Some((b.skill_id, b.skill_level)))
        .into_iter()
        .any(|(id, level)| {
            world.data.skill_data.get(id, level).is_some_and(|s| {
                s.effects.iter().any(|e| {
                    matches!(
                        e,
                        crate::model::skill::effects::SkillEffect::KnockBack {
                            knock_down: true,
                            ..
                        }
                    )
                })
            })
        })
}

/// `Hide.onStart` — a player goes invisible, and every creature that had them
/// targeted lets go: a monster forgets its whole aggro list (and, with it
/// empty, calms down), and each stops its swing and cast.
///
/// Java first idles the hider's own AI when its saved next intention is
/// `ATTACK`; the port saves only moves, skills and item uses, so that arm
/// cannot fire.
pub(crate) fn hide_start(world: &mut World, oid: i32) {
    use crate::model::components::combat::TargetRef;
    if !world.objects.has_component::<crate::model::Player>(&oid) {
        return;
    }
    // Read before `setInvisible`, which drops the players' selections.
    let watchers: Vec<i32> = crate::game_loop::space::visibility::visible_creatures(world, oid)
        .into_iter()
        .filter(|&c| {
            world
                .objects
                .get_component::<TargetRef>(&c)
                .is_some_and(|t| t.0 == Some(oid))
                || world
                    .objects
                    .get_component::<crate::model::npc::NpcAi>(&c)
                    .is_some_and(|ai| ai.target == oid)
        })
        .collect();
    crate::game_loop::space::visibility::set_invisible(world, oid, true);
    for watcher in watchers {
        if world
            .objects
            .has_component::<crate::model::npc::AggroList>(&watcher)
        {
            // `clearAggroList()`, then `setTarget(null)` on the emptied list.
            crate::game_loop::ai::go_calm(world, watcher);
        }
        if let Some(ai) = world
            .objects
            .get_component_mut::<crate::model::npc::NpcAi>(&watcher)
            && ai.target == oid
        {
            ai.target = 0;
        }
        // `abortAttack()`, `abortCast()` — with the target already dropped,
        // `canAbortCast` passes whatever the cast's phase — and a player's
        // `setIntention(IDLE)`.
        crate::game_loop::combat::abort_attack(world, watcher);
        crate::game_loop::skills::cast::abort_cast_when_untargeted(world, watcher);
        world
            .objects
            .remove_component::<crate::model::components::combat::Intent>(&watcher);
    }
    super::refresh_abnormal_visuals(world, oid);
}

/// `Hide.onExit` — visible again, unless the player is spectating.
pub(crate) fn hide_exit(world: &mut World, oid: i32) {
    if !world.objects.has_component::<crate::model::Player>(&oid)
        || crate::game_loop::space::observation::is_observing(world, oid)
        || crate::game_loop::olympiad::is_observing(world, oid)
    {
        return;
    }
    crate::game_loop::space::visibility::set_invisible(world, oid, false);
}

/// `Detection.instant` — a player strips `HIDE` off an invisible player,
/// unless the two share a party, a clan or an alliance.
pub(crate) fn detection(world: &mut World, caster_oid: i32, target_oid: i32) {
    use crate::model::Player;
    let (Some(me), Some(them)) = (
        world.objects.get_component::<Player>(&caster_oid),
        world.objects.get_component::<Player>(&target_oid),
    ) else {
        return;
    };
    let (my_clan, my_ally, their_clan, their_ally) =
        (me.clan_id, me.ally_id, them.clan_id, them.ally_id);
    let invisible = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&target_oid)
        .is_some_and(|f| f.hidden);
    if !invisible
        || crate::game_loop::party::same_party(world, caster_oid, target_oid)
        || (my_clan > 0 && my_clan == their_clan)
        || (my_ally > 0 && my_ally == their_ally)
    {
        return;
    }
    expire_buffs_where(world, target_oid, |_, buff| buff.abnormal_type == "HIDE");
}

/// `Blink.instant`, behind its `canStart` (`!effected.cannotEscape()`).
/// Java never consults `canStart` for an instant effect, so a blink under an
/// escape block goes through there; the port keeps the gate its comment
/// intends ("you cannot use Blink").
pub(crate) fn blink(
    world: &mut World,
    effected_oid: i32,
    angle: i32,
    range: i32,
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    if crate::game_loop::skills::abnormal::cannot_escape(world, effected_oid) {
        return;
    }
    let Some(at) = maybe_position(world, effected_oid) else {
        return;
    };
    let (x, y, z) =
        position::heading_offset(&at, at.heading, (angle as f64).to_radians(), range as f64);
    let dest = world
        .geo_of(effected_oid)
        .get_valid_location(at.x, at.y, at.z, x, y, z);
    fly_creature_to(world, effected_oid, dest, fly_type, timing);
}

/// `Compelling.onStart` — `setRunning()` and `setIntention(MOVE_TO)` the
/// effector's spot, after `canStart`: never a raid, never a non-attackable
/// NPC, and only a playable or an attackable. `calcSuccess` is never asked:
/// Java only consults it for instant effects. Its `notifyAction(AFRAID)` is a
/// no-op on this revision (no AI handles `AFRAID`), and its `onActionTime` is
/// never scheduled (no `ticks`), and would throw on the `null` effector it
/// passes.
pub(crate) fn compelling_start(world: &mut World, caster_oid: i32, target_oid: i32) {
    let attackable = npc::npc_template(world, target_oid).is_some_and(|t| t.is_attackable_class());
    // `isNpc() && !isAttackable()` is subsumed by the closing
    // `isPlayable() || isAttackable()` (a summon is playable, not an NPC).
    if npc::is_raid_npc(world, target_oid)
        || !(helpers::is_playable(world, target_oid) || attackable)
    {
        return;
    }
    let (Some(_), Some(dest)) = (
        maybe_position(world, target_oid),
        maybe_position(world, caster_oid),
    ) else {
        return;
    };
    if let Some(client_id) = helpers::client_for_player(world, target_oid) {
        crate::game_loop::client::actions::set_running(world, target_oid, true);
        // `PlayerAI.onIntentionMoveTo`, its rest and busy branches included.
        crate::game_loop::space::position::on_intention_move_to(
            world,
            client_id,
            target_oid,
            (dest.x, dest.y, dest.z),
        );
    } else {
        npc::ai::set_running(world, target_oid);
        npc::ai::set_move_to_intention(world, target_oid, dest.x, dest.y, dest.z);
    }
}
