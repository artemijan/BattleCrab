use super::apply_buff_to_npc;
use super::attribute_mod;
use super::buffs_snapshot;
use super::calc_general_trait_bonus;
use super::casting_resists_abnormal;
use super::creature_level;
use super::creature_name;
use super::expire_buffs_where;
use super::merge_attack_traits;
use super::merge_defence_traits;
use super::merge_skill_rates;
use super::recompute_max_vitals;
use super::rolls::calc_skill_mastery;
use super::schedule_dam_over_time;
use crate::game_loop::net::broadcast;
use crate::game_loop::{helpers, skills};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::formulas;
use data::model::skill::Skill;
use data::model::skill::abnormal::abnormal_type_client_id;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

/// `Grow.onStart` / `Grow.onExit` — swap an NPC's collision cylinder between
/// its template's normal and `grown` measurements.
///
/// Java reads the template on both edges rather than remembering what it
/// replaced, so a mob that grew keeps its *template's* normal size on exit even
/// if something else changed the cylinder meanwhile. Ported as written: it is
/// the same read either way, just a different pair of fields.
///
/// A template with no `grown` values (0.0) is left alone — Java would shrink it
/// to nothing, which is plainly not the intent and which no carrier hits, since
/// every NPC that casts a `Grow` skill declares both.
pub(crate) fn set_collision_grown(world: &mut World, npc_oid: i32, grown: bool) {
    let Some(size) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
        .map(|t| {
            if grown {
                (t.collision_radius_grown, t.collision_height_grown)
            } else {
                (t.collision_radius, t.collision_height)
            }
        })
        .filter(|(r, h)| *r > 0.0 && *h > 0.0)
    else {
        return;
    };
    if let Some(c) = world
        .objects
        .get_component_mut::<data::model::components::space::Collision>(&npc_oid)
    {
        c.radius = size.0;
        c.height = size.1;
    }
}

/// The continuous half of Java `Skill.applyEffects` — everything that turns a
/// cast into one timed `ActiveBuff` on the target — split out from the instant
/// (damage/heal) half above so it can be driven on its own.
///
/// `abnormal_time_override` is Java's `abnormalTime` parameter: `None` uses the
/// skill's own `abnormalTime`, `Some(secs)` overrides it. Buff restore at login
/// is the caller that passes it, mirroring Java `restoreEffects`'
/// `skill.applyEffects(this, this, false, remainingTime)` — the `instant =
/// false` there is exactly why this half has to be separable, since a restored
/// buff must not re-fire the skill's damage or heal.
pub(crate) fn apply_continuous_effects(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    abnormal_time_override: Option<i32>,
) -> bool {
    // Continuous effects → one ActiveBuff on the target (`applyEffects`).
    let buff_effects = skill.stat_modifier_effects();
    if buff_effects.is_empty() && !lands_without_modifiers(skill) {
        return false;
    }

    if resists_outright(world, caster_oid, target_oid, skill) {
        return false;
    }
    if land_roll_resists(world, caster_oid, target_oid, skill) {
        return false;
    }
    if landing_refused(world, caster_oid, target_oid, skill) {
        return false;
    }

    let pulsed_abnormals = strip_pulsed_abnormals(world, target_oid, skill);

    // `Formulas.calcEffectAbnormalTime`, which every `BuffInfo` runs through its
    // constructor:
    //
    // ```java
    // int time = (skill == null) || skill.isPassive() || skill.isToggle() ? -1 : skill.getAbnormalTime();
    // if ((skill != null) && !skill.isStatic() && calcSkillMastery(caster, skill)) time *= 2;
    // ```
    //
    // **A Skill Mastery proc doubles the duration.** This is a second, wholly
    // independent roll from the one `apply_reuse` makes to collapse the
    // cooldown, and — unlike that one — it is *not* gated to `operateType A1`:
    // Java excludes only static skills here. So an Eva's Saint who learns Skill
    // Mastery (331, level 77) rolls it on every buff they land and sometimes
    // gets twice the duration, which is the whole reason the skill is worth
    // 11 M SP to a healer. `magic_type == 2` is `isStatic()`.
    //
    // The passive/toggle `-1` branch is shape, not behaviour: no toggle on this
    // dist declares an `abnormalTime`, so it is already 0 → permanent.
    let mastered = skill.magic_type != 2 && calc_skill_mastery(world, caster_oid);
    let base_abnormal_time = if mastered {
        skill.abnormal_time * 2
    } else {
        skill.abnormal_time
    };
    // Java `BuffInfo.setAbnormalTime` is applied only for a *positive* override
    // ("if equal or lesser than zero will be ignored"), so a bad stored value
    // falls back to the skill's own duration rather than making the buff permanent.
    // It also lands *after* the constructor, so an override beats the doubling.
    let abnormal_time = abnormal_time_override
        .filter(|&t| t > 0)
        .unwrap_or(base_abnormal_time);
    // Java `EffectList` only schedules a stop task when the effect's time is
    // positive; a toggle or a 0-`abnormalTime` buff (e.g. Super Haste 7029,
    // `operateType=T`) persists until it's toggled/removed. Model that as a
    // sentinel expiry with no `BuffExpire` schedule, else it would vanish the
    // same tick it lands.
    let permanent = abnormal_time <= 0;
    let expires_at_tick = if permanent {
        u64::MAX
    } else {
        world.tick + abnormal_time as u64 * 10
    };
    let buff = ActiveBuff {
        skill_id: skill.id,
        skill_level: skill.level,
        abnormal_type_client_id: abnormal_type_client_id(&skill.abnormal_type),
        abnormal_type: skill.abnormal_type.clone(),
        abnormal_level: skill.abnormal_level,
        slot: skill.buff_slot(),
        expires_at_tick,
        abnormal_time: if permanent { 0 } else { abnormal_time },
        // `BuffInfo.isDisplayedForEffected()`. A self-continuous skill that
        // also has `<selfEffects>` shows no icon to anyone but the caster.
        displayed: !skill.self_continuous
            || caster_oid == target_oid
            || skill.self_effects.is_empty(),
        passive: false,
        // `Faceoff`, `DuelistFury` and `Disarm` are `canStart: isPlayer()`:
        // on anyone else the buff lands without their flag.
        effect_flags: if world
            .objects
            .has_component::<data::model::Player>(&target_oid)
        {
            skill.effect_flags()
        } else {
            skill.effect_flags()
                & !(data::model::skill::effect_flag::FACEOFF
                    | data::model::skill::effect_flag::DUELIST_FURY
                    | data::model::skill::effect_flag::DISARMED)
        },
        item_potion: world.skill_item_potion,
        blocked_abnormals: [skill.blocked_abnormals(), pulsed_abnormals].concat(),
        abnormal_visuals: skill.abnormal_visuals.clone(),
        effector_oid: caster_oid,
        in_use: true,
        hide_start_message: abnormal_time_override.is_some(),
        sub_level: skill.sub_level,
        aura: skill.is_aura(),
        effects: buff_effects,
    };
    // A buff whose type a cancel holds down waits with it: a re-cast must not
    // be a way around the suppression.
    if super::suppress::joins_suppressed(world, target_oid, skill, &buff) {
        return false;
    }
    // Java `Skill.applyEffects`, inside the `if (addContinuousEffects)` branch
    // and immediately after `EffectList.add(info)`: "Check for mesmerizing
    // debuffs and increase resist level." Position matters — it is on the
    // *landed* path, past the resist roll, so a debuff that keeps failing never
    // builds the resistance that would lock it out (G34 S2).
    //
    // `addContinuousEffects` is `isToggle() || (isContinuous() && …)`, so an
    // instant-only debuff does not accrue; `increase_resist_level` filters the
    // `NONE` property and the can't-accrue targets (every player on this dist).
    if skill.is_debuff
        && (skill.is_continuous
            || skill.operate_type == data::model::skill::target::OperateType::Toggle)
    {
        crate::game_loop::stats::basic_property::increase_resist_level(
            world,
            target_oid,
            skill.basic_property,
        );
    }

    if reset_aura_clock(
        world,
        target_oid,
        skill,
        abnormal_time,
        permanent,
        expires_at_tick,
    ) {
        return true;
    }

    // `EffectList.addActive`'s stacking verdict, asked before anything that
    // only a *landed* buff may do: a player already under a stronger buff of
    // the same abnormal type refuses this one, and Java then adds no
    // `BuffInfo` — no `onStart`, no ticks, no `_effector` record. Java runs
    // `continuousInstant` ahead of the refusal, which leaves a refused
    // `Disarmor` holding its slot blocked for good; the port does what Java
    // means and starts nothing for a refused buff. An NPC's `EffectList` is
    // the same class: it refuses alike.
    if world
        .objects
        .get_component::<Buffs>(&target_oid)
        .is_some_and(|b| {
            data::model::player_buffs::stacking_verdict(
                &world.data,
                b,
                skill.id,
                skill.level,
                &skill.abnormal_type,
                skill.abnormal_level,
                caster_oid,
            )
            .is_none()
        })
    {
        return false;
    }
    // Arm the poison/bleed damage-over-time ticks (Java `BuffInfo.
    // scheduleEffects` → `scheduleAtFixedRate`). The recurring `DamOverTimeTick`
    // self-terminates once this buff's `BuffExpire` removes it or the target
    // dies; done here so it covers both NPC and player targets.
    // `recalculateStats(true)`'s copy of the old maps, for the
    // `broadcastModifiedStats` diff below (players only).
    let stats_before = crate::game_loop::character::player_info::stat_snapshot(world, target_oid);
    let chain = super::damage::new_tick_chain(world, target_oid, skill.id, caster_oid);
    schedule_dam_over_time(world, caster_oid, target_oid, skill, chain);
    super::schedule_get_momentum(world, target_oid, skill, chain);

    let knocked_down = knocked_down_by_other(world, target_oid, skill);

    continuous_instant_starts(world, caster_oid, target_oid, skill, knocked_down);
    // `MagicMpCost.onStart` / `Reuse.onStart` — same place, same reasoning.
    merge_skill_rates(world, target_oid, skill);

    // NPC target: buffs modify the mob's server-side stats (no buff icons —
    // those are self-only — and no NpcInfo re-broadcast, so a speed change
    // isn't reflected client-side until respawn; the combat math uses it now).
    if crate::game_loop::combat::is_npc_oid(target_oid) {
        land_on_npc(
            world,
            caster_oid,
            target_oid,
            skill,
            buff,
            abnormal_time_override,
            permanent,
            expires_at_tick,
        );
        // The NPC branch is the *success* tail, not a guard: the buff was
        // applied, so an `onStart` side effect keyed on landing (the DoT
        // magic-crit burst) is due.
        return true;
    }
    land_on_player(
        world,
        caster_oid,
        target_oid,
        skill,
        buff,
        abnormal_time_override,
        permanent,
        expires_at_tick,
        stats_before,
    )
}

/// Whether a skill with no stat modifier still lands as a timed buff: its
/// work is periodic, a state flag, an effect that lives outside the stat map,
/// or a bare abnormal. Without one of these the buff is dropped whole.
fn lands_without_modifiers(skill: &Skill) -> bool {
    // A `DamOverTime` (poison/bleed) debuff has no stat modifier but still
    // lands as a timed buff (for the icon + expiry) whose ticks are armed
    // below — so it must not bail here on an empty `buff_effects`.
    // Any effect whose whole job happens on the periodic tick chain: it carries
    // no stat modifier, but the buff must still land (for the icon, the expiry
    // and — crucially — to keep the tick chain alive, which stops the moment
    // the buff is gone).
    let has_periodic = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::DamOverTime { .. }
                | SkillEffect::DamOverTimePercent { .. }
                | SkillEffect::MagicalDamageOverTime { .. }
                | SkillEffect::HealOverTime { .. }
                | SkillEffect::ManaDamOverTime { .. }
                | SkillEffect::ManaHealOverTime { .. }
                | SkillEffect::RecoverVitalityInPeaceZone { .. }
                | SkillEffect::MpConsumePerLevel { .. }
                | SkillEffect::Relax { .. }
                | SkillEffect::ChameleonRest { .. }
                | SkillEffect::Fear { .. }
                | SkillEffect::FakeDeath { .. }
                | SkillEffect::CallSkillOnActionTime { .. }
                | SkillEffect::Synergy { .. }
                | SkillEffect::SkillTurningOverTime { .. }
        )
    });
    // Blessing of Protection, DefenceTrait (Mental Shield / Resist Shock) and
    // VampiricAttack (Vampiric Rage) likewise carry no `StatModifier` and must
    // still land as a timed buff (their abnormal + duration). That is a
    // statement about the *shape* of their effects, not about coverage: two of
    // the three are fully modelled — `DefenceTrait` merges into
    // `DefenceTraits` further down this function, and `VampiricAttack` pumps
    // `AbsorbDamagePercent`/`VampiricSum`, which `combat::damage`'s
    // `absorb_damage_to_hp` reads. They just do it outside the buff's stat map.
    // Stun/sleep/paralyze/root carry no stat modifier either — their whole
    // mechanic is the abnormal flag — so they must survive this guard too.
    // State-only effects carry no stat modifier: the CC flags, and
    // `BlockAbnormalSlot`'s blocked-type set. Both must survive the
    // empty-effects guard or the buff is dropped whole and never lands.
    let has_state_flag = skill.effect_flags() != 0 || !skill.blocked_abnormals().is_empty();
    // `Transformation` also carries no stat modifier of its own (the transform
    // template's stat/speed overrides apply separately) but must still land as
    // a timed `TRANSFORM` buff — that buff's expiry is what drives the revert.
    let has_iconless_buff = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::ProtectionBlessing
                | SkillEffect::DefenceTrait { .. }
                | SkillEffect::VampiricAttack { .. }
                | SkillEffect::MagicMpCost { .. }
                | SkillEffect::Reuse { .. }
                | SkillEffect::DamageShield { .. }
                | SkillEffect::Transform { .. }
                | SkillEffect::ChangeBody { .. }
                // Pumped onto the summons by scanning the owner's buff list.
                | SkillEffect::ServitorShare { .. }
                | SkillEffect::AttackTrait { .. }
                // `TargetMe` carries no stat modifier and stamps no
                // `effect_flag` — its whole mechanic is the `LockedTarget`
                // component, which `handle_buff_expire` clears. Without this
                // the buff is dropped by the guard, the expiry hook never
                // runs, and the taunt lock becomes **permanent**. Fifth slice
                // caught by this guard; any new modifier-less effect must join
                // one of its three categories.
                | SkillEffect::TargetMe
                // `SkillEvasion` likewise: its contribution lives in a
                // per-magicType map that only `handle_buff_expire` unmerges,
                // so a dropped buff makes the dodge chance permanent.
                | SkillEffect::SkillEvasion { .. }
            // `Lucky` is an empty effect in Java too — `Player.isLucky()` asks
            // whether the buff is *present*, so landing is the whole job.
            | SkillEffect::Lucky
            // `Grow` is modifier-less in the same way: the swell is applied by
            // its `onStart` and undone by `handle_buff_expire`, so a buff
            // dropped by this guard would leave the mob permanently grown.
            // Every real carrier also has a stat half (Might 4028 pumps PAtk),
            // which is why this was survivable — but relying on a *sibling*
            // effect to keep the buff alive is exactly the trap the comments
            // above record, so `Grow` joins the list on its own account.
            | SkillEffect::Grow
            // `Distrust`'s forced target is undone only by `handle_buff_expire`.
            | SkillEffect::Distrust
            // `AirBind`'s bound mark is undone only by `handle_buff_expire`.
            | SkillEffect::AirBind
            // Its grant is written *after* the buff lands (by `night_stats`),
            // so at guard time it looks modifier-less. Tenth slice caught here.
            | SkillEffect::NightStatModify { .. }
            // The listener-shaped triggers: Java attaches their listener to
            // the **buff**, and this port finds them by scanning the bearer's
            // buff list, so a dropped buff means the trigger never fires at
            // all. Seventh and eighth slices caught by this guard; the dealt
            // side joined when its dance carriers (A2) became reachable.
            | SkillEffect::TriggerSkillByDamageDealt { .. }
            | SkillEffect::TriggerSkillByDamageReceived { .. }
            | SkillEffect::TriggerSkillByMagicType { .. }
            | SkillEffect::TriggerSkillBySkill { .. }
            | SkillEffect::TriggerSkillBySkillDamage { .. }
            | SkillEffect::TriggerSkillByKill { .. }
            | SkillEffect::TriggerSkillByAvoid { .. }
            | SkillEffect::TriggerSkillByDeathBlow { .. }
            | SkillEffect::GiveItemByExp { .. }
            // Its invisibility is undone by the buff's exit.
            | SkillEffect::Hide
            // Listeners, found on the bearer when the event comes.
            | SkillEffect::AbsorbDamage { .. }
            | SkillEffect::CheatDeath { .. }
            | SkillEffect::BlockSkill { .. }
            | SkillEffect::ResistSkill { .. }
            | SkillEffect::TriggerSkillByHpPercent { .. }
            | SkillEffect::EnableCloak
            | SkillEffect::IgnoreDeath
            | SkillEffect::BlockLifeDrain
            | SkillEffect::CrystalGradeModify { .. }
            | SkillEffect::Disarmor { .. }
            | SkillEffect::Compelling
            | SkillEffect::ReplaceSkillBySkill { .. }
            // The Limit debuffs carry nothing else; their buffs' exit raises them.
            | SkillEffect::LimitSkill
            | SkillEffect::TrackLimitedSkill
            // Its lock is lifted by the buff's exit.
            | SkillEffect::DisableSkill { .. }
            // Their punishment starts in `onStart` (`control::start_effects`)
            // and ends with the buff's exit, so the buff must land.
            | SkillEffect::BlockParty
            | SkillEffect::BlockAction { .. }
            // `Flag`'s PvP flag likewise: `onStart` raises it, the exit drops it.
            | SkillEffect::PvpFlag
            // Empty in Java: the buff and its icon are the whole effect.
            | SkillEffect::AttackBehind
            | SkillEffect::ChangeFishingMastery
        )
    });
    // A skill with no `<effect>` but an abnormal type is a bare abnormal
    // (Forbidden to Die's `BLOCK_RESURRECTION`, 387 such on this dist):
    // Java's `applyEffects` adds its `BuffInfo` all the same.
    let bare_abnormal = skill.effects.is_empty()
        && !skill.abnormal_type.is_empty()
        && skill.abnormal_type != "NONE";
    has_periodic || has_iconless_buff || has_state_flag || bare_abnormal
}

/// `calcEffectSuccess`'s first resist clause, ahead of the roll: a target
/// that is **casting** a skill whose `<abnormalResists>` names this skill's
/// `abnormalType` shrugs it off outright. That is what makes the long-ritual
/// skills uninterruptible — 176 skills declare a list, 146 of them the full
/// crowd-control set.
///
/// Then the `SPHERIC_BARRIER_RANGE` clause (Spallation): a debuff from
/// farther than the range is resisted. Either way the caster hears
/// `C1_HAS_RESISTED_YOUR_S2` and sees the `RESISTED` popup. True when resisted.
fn resists_outright(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    if skill.is_debuff
        && caster_oid != target_oid
        && (casting_resists_abnormal(world, target_oid, &skill.abnormal_type)
            // `AbnormalShield`: a block left spends one and resists.
            || super::control::consume_abnormal_shield(world, target_oid)
            || {
            let range = crate::game_loop::helpers::stat_value(
                world,
                target_oid,
                data::model::stats::Stat::SphericBarrierRange,
                0.0,
            );
            range > 0.0
                && crate::game_loop::space::distance::distance_3d(world, caster_oid, target_oid)
                    .is_some_and(|d| d > range)
        })
    {
        use network::server_packets::{self, SmParam, sm_ids};
        let target_name = super::creature_name(world, target_oid);
        crate::game_loop::helpers::send_sm_to_player(
            world,
            caster_oid,
            sm_ids::C1_HAS_RESISTED_YOUR_S2,
            &[SmParam::Text(target_name), skill.name_param()],
        );
        crate::game_loop::helpers::send_to_player(
            world,
            caster_oid,
            server_packets::ex_magic_attack_info(
                caster_oid,
                target_oid,
                server_packets::magic_attack_info::RESISTED,
            ),
        );
        return true;
    }
    false
}

/// Debuff landing roll — Java `Formulas.calcEffectSuccess`. A bad skill with
/// an `activateRate` (≠ -1) can be resisted: compute the chance, roll it, and
/// report the outcome to the caster with the computed chance baked in — a
/// "landed with X% chance on <target>" line on success, or a
/// "<target> has resisted <skill>: X%" line on a failed roll (which also skips
/// the buff and its DoT ticks). Self-targeted casts never resist (Java's
/// `target != attacker`). Buffs and always-land debuffs (`-1`) fall straight
/// through. `activateRate == -1` is filtered here so those consume no roll
/// (keeps the ordering of the remaining rolls stable). Both lines are
/// single-target only so an AoE debuff doesn't spam one line per target.
///
/// True when the target resisted.
///
/// Java gates this on **`activateRate != -1` alone** — not on `isBad()`.
/// `Skill.applyEffects` runs `_operateType.isContinuous() && calcEffectSuccess(…)`
/// for every continuous skill, and `calcEffectSuccess` returns early only for
/// the `-1` sentinel. Three learnable skills on this dist fall in the gap an
/// `isBad()` gate would open:
///
/// - **Veil (106)** — `isDebuff`, `activateRate 70`, trait `DERANGEMENT`, and
///   *no* `<effectPoint>` at all, so `effectPoint < 0` is false. Gated on
///   `isBad()` it would be an unresistable mesmerize.
/// - **Greater Heal (1217)** / **Greater Group Heal (1219)** — `activateRate 0`
///   with no `<lvlBonusRate>`, so `baseMod` is a flat 30 and the
///   `LIFE_FORCE_OTHERS` regeneration rides along only ~30 % of the time when
///   the heal is cast on *someone else*. The instant heal is a separate
///   (non-continuous) effect and always lands; it is the over-time half that
///   rolls. Surprising, but it is what the formula says.
fn land_roll_resists(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    if caster_oid != target_oid && skill.activate_rate != -1 {
        let target_level = creature_level(world, target_oid);
        // Java: `skill.isDebuff() ? target.getStat().getValue(RESIST_ABNORMAL_DEBUFF, 1) : 1`.
        let debuff_resist_mod = if skill.is_debuff {
            helpers::stat_mul(
                world,
                target_oid,
                data::model::stats::Stat::ResistAbnormalDebuff,
            )
        } else {
            1.0
        };
        let rate = formulas::land_rate::calc_effect_land_rate(
            skill.magic_level,
            skill.activate_rate,
            skill.lvl_bonus_rate,
            target_level,
            debuff_resist_mod,
            // `calcEffectSuccess`'s `elementMod` — an elemental debuff lands
            // more easily on a target weak to its element.
            attribute_mod(world, caster_oid, target_oid, skill),
            calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false),
            // The two `<basicProperty>` terms — a stat subtracted inside
            // `baseMod`, and the mesmerizing-debuff chain multiplied after the
            // clamp (G34 S2, `game_loop::stats::basic_property`).
            crate::game_loop::stats::basic_property::abnormal_resist(
                world,
                target_oid,
                skill.basic_property,
            ),
            crate::game_loop::stats::basic_property::resist_bonus(
                world,
                target_oid,
                skill.basic_property,
            ),
            formulas::land_rate::LandRateBounds::of(&world.cfg.character),
        );
        // Java: resisted when `finalRate <= Rnd.get(100)` (0-99). Roll before the
        // message so the outcome line reflects it and the roll order stays stable.
        let resisted = rate <= world.roll(100) as f64;
        if skill.affect_scope == data::model::skill::target::AffectScope::Single {
            // Two of this server's own messages (ids 9000/9001), so the client
            // renders and colours them like any other rather than receiving a
            // sentence we formatted. They only display on a client whose
            // SystemMsg table carries them.
            use commons::system_messages::SmValue;
            use commons::system_messages::generated::{
                C1_HAS_RESISTED_S2_CHANCE_WAS_S3, S1_LANDED_ON_C2_CHANCE_WAS_S3,
            };
            let target_name = creature_name(world, target_oid);
            let spell = SmValue::Skill {
                id: skill.id,
                level: skill.level,
            };
            let chance = rate as i32;
            let message = if resisted {
                C1_HAS_RESISTED_S2_CHANCE_WAS_S3::new(target_name, spell, chance)
            } else {
                S1_LANDED_ON_C2_CHANCE_WAS_S3::new(spell, target_name, chance)
            };
            helpers::send_to_player(world, caster_oid, server_packets::system_message(&message));
        }
        if resisted {
            return true;
        }
    }
    false
}

/// The `EffectList.add`/`addActive` gates that refuse a buff before it lands:
/// a dead target, a debuff block, Duelist's Fury, a buff block and a blocked
/// abnormal slot.
pub(super) fn landing_refused(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    // `EffectList.add`'s first gate: nothing lands on the dead but a skill
    // that stays after death ("Even in retail if you are dead with Lv. 3
    // Shillien's Breath, it will disappear instead of going 1 level down").
    if !skill.stay_after_death && helpers::is_dead(world, target_oid) {
        return true;
    }
    // `Formulas.calcMagicAffected`: a target under `DEBUFF_BLOCK` (Mystic
    // Immunity, Celestial Shield) refuses every incoming debuff outright — no
    // roll, no partial landing. Self-cast is exempt for the same reason the
    // resist roll is: Java compares `target != attacker`.
    if skill.is_debuff
        && caster_oid != target_oid
        && (crate::game_loop::skills::abnormal::is_debuff_blocked(world, target_oid)
            // `EffectList.add`'s same test: a GM (a player — `isGM()` is
            // player-only) whose access level may not give damage
            // (`canGiveDamage`) lands no debuff either.
            || world
                .objects
                .get_component::<data::model::Player>(&caster_oid)
                .is_some_and(|p| {
                    p.is_gm(&world.data) && !p.access_level_def(&world.data).give_damage
                }))
    {
        return true;
    }
    // `EffectList.add`, the same branch: a player without Duelist's Fury
    // lands no debuff on a player with it.
    if skill.is_debuff
        && caster_oid != target_oid
        && crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid)
    {
        return true;
    }
    // The mirror image, from `EffectList.add`:
    // `if (info.getEffected().isBuffBlocked() && !skill.isBad()) return;`.
    // Note it keys on `isBad()` (effectPoint < 0) rather than `isDebuff()`, and
    // has **no self-cast exemption** — Dance of Medusa stops the victim
    // buffing themselves too, which is the point of it (G34 S3).
    if !skill.is_bad() && crate::game_loop::skills::abnormal::is_buff_blocked(world, target_oid) {
        return true;
    }

    // `EffectList.addActive`'s blocked-slot gate: a buff whose abnormal type is
    // in the target's blocked set (from a live `BlockAbnormalSlot`) can't land
    // at all. This is what keeps two Prophecies off the same character.
    // "NONE" is the no-abnormal sentinel and is never blockable.
    if skill.abnormal_type != "NONE" {
        let blocked = world
            .objects
            .get_component::<Buffs>(&target_oid)
            .is_some_and(|b| {
                b.0.iter()
                    .any(|x| x.blocked_abnormals.contains(&skill.abnormal_type))
            });
        if blocked {
            return true;
        }
    }
    false
}

/// `CallSkillOnActionTime.onStart`: strip whatever the bearer holds of the
/// pulsed skill's abnormal type, then block that type for as long as the
/// aura is up (`onExit` unblocks — here the block simply leaves with the
/// buff that carries it). It is what keeps a second knight's aura off an
/// aura holder, and the holder's own pulse off themselves. A synergy pulse
/// is exempt: it is meant to land on the holder too.
///
/// Returns the pulsed abnormal types, which the landing buff then blocks.
fn strip_pulsed_abnormals(world: &mut World, target_oid: i32, skill: &Skill) -> Vec<String> {
    let pulsed_abnormals: Vec<String> = skill
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::CallSkillOnActionTime {
                skill_id,
                skill_level,
                ..
            } => world
                .data
                .skill_data
                .get(*skill_id, *skill_level)
                .filter(|s| !s.synergy)
                .map(|s| s.abnormal_type.clone()),
            _ => None,
        })
        .collect();
    if !pulsed_abnormals.is_empty() {
        expire_buffs_where(world, target_oid, |_, b| {
            pulsed_abnormals.contains(&b.abnormal_type)
        });
    }
    pulsed_abnormals
}

/// `Skill.applyEffects`: "Aura skills reset the abnormal time." An aura
/// (`A5`/`A6`/`AU`) the target already holds is not added again — no
/// stacking, no exit and start — its clock just starts over (a timed one;
/// `resetAbnormalTime` leaves a permanent one be).
/// `getBuffInfoBySkillId`: the first `BuffInfo` of the skill, whoever cast it.
///
/// True when the target already held the aura, which ends the landing.
fn reset_aura_clock(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    abnormal_time: i32,
    permanent: bool,
    expires_at_tick: u64,
) -> bool {
    if skill.is_aura()
        && let Some((existing_time, existing_effector)) = buffs_snapshot(world, target_oid, |b| {
            (b.skill_id == skill.id).then_some((b.abnormal_time, b.effector_oid))
        })
        .first()
        .copied()
    {
        if existing_time > 0 && !permanent {
            if let Some(b) = world
                .objects
                .get_component_mut::<Buffs>(&target_oid)
                .and_then(|b| {
                    b.0.iter_mut()
                        .find(|x| x.skill_id == skill.id && x.effector_oid == existing_effector)
                })
            {
                b.abnormal_time = abnormal_time;
                b.expires_at_tick = expires_at_tick;
            }
            world.scheduler.schedule(
                expires_at_tick,
                ScheduledTask::BuffExpire {
                    player_object_id: target_oid,
                    skill_id: skill.id,
                    effector_oid: existing_effector,
                },
            );
        }
        return true;
    }
    false
}

/// Java's `ACTIVE_KNOCKBACKS`: a creature already held down by one
/// knock-down is not thrown again by another. A buff this skill is about to
/// replace does not count — Java exits it (clearing the entry) before the
/// new one starts.
///
/// The set is static and only `onExit` clears it, so in Java the *instant*
/// push — which has no exit — marks its victim for the life of the server
/// and can never move them twice. That half is a leak, not a rule, and is
/// not reproduced: an instant push is never guarded here.
fn knocked_down_by_other(world: &World, target_oid: i32, skill: &Skill) -> bool {
    buffs_snapshot(world, target_oid, |b| {
        let replaced = if skill.abnormal_type == "NONE" {
            b.skill_id == skill.id
        } else {
            b.abnormal_type == skill.abnormal_type
        };
        (!replaced).then_some((b.skill_id, b.skill_level))
    })
    .into_iter()
    .any(|(id, level)| {
        world.data.skill_data.get(id, level).is_some_and(|s| {
            s.effects.iter().any(|e| {
                matches!(
                    e,
                    SkillEffect::KnockBack {
                        knock_down: true,
                        ..
                    }
                )
            })
        })
    })
}

/// The `onStart`/`continuousInstant` hooks that run as the buff lands, for
/// NPC and player targets alike.
///
/// `DefenceTrait.onStart` — merge the buff's per-trait resistances. Done
/// here, above the NPC/player split, because a resisted mob is as real as a
/// resisted player.
fn continuous_instant_starts(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    knocked_down: bool,
) {
    for effect in &skill.effects {
        match effect {
            SkillEffect::DefenceTrait { traits } => merge_defence_traits(world, target_oid, traits),
            // `AttackTrait.onStart` — the attacker-side twin. Note it merges
            // onto the **effected**, which for these self-buffs is the caster.
            SkillEffect::AttackTrait { traits } => merge_attack_traits(world, target_oid, traits),
            // `Grow.onStart` — `setCollisionHeight/Radius(getTemplate()
            // .getCollision*Grown())`, NPCs only.
            SkillEffect::Grow => set_collision_grown(world, target_oid, true),
            // `continuousInstant`; the `onStart` hooks run from
            // `control::start_effects` once the buff is on.
            SkillEffect::AirBind => super::control::air_bind_start(world, target_oid),
            SkillEffect::Disarm => crate::game_loop::items::disarm_start(world, target_oid),
            // `continuousInstant`, run as the buff lands.
            SkillEffect::Disarmor { slot } => {
                crate::game_loop::items::disarmor_start(world, target_oid, *slot)
            }
            SkillEffect::AbsorbDamage { damage, per } => {
                super::triggers::listeners::absorb_damage_start(world, target_oid, *damage, *per)
            }
            // `KnockBack.continuousInstant` — `startParalyze()`, raid or not,
            // then the knock-down push unless one already holds the victim.
            SkillEffect::KnockBack {
                distance,
                knock_down: true,
                fly_type,
                timing,
            } => {
                super::control::start_paralyze(world, target_oid);
                if !knocked_down {
                    super::knock_back(
                        world, caster_oid, target_oid, *distance, true, *fly_type, *timing,
                    );
                }
            }
            _ => {}
        }
    }
}

/// The NPC landing: the buff goes onto the mob's server-side stats, then the
/// max-vital heal, the `onStart` hooks and the expiry.
fn land_on_npc(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    buff: ActiveBuff,
    abnormal_time_override: Option<i32>,
    permanent: bool,
    expires_at_tick: u64,
) {
    apply_buff_to_npc(world, target_oid, buff, skill.id);
    if abnormal_time_override.is_none() {
        super::vitals::max_vital_heal(world, target_oid, skill);
    }
    super::control::start_effects(world, caster_oid, target_oid, skill);
    if !permanent {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id: skill.id,
                effector_oid: caster_oid,
            },
        );
    }
    crate::game_loop::skills::limits::on_landed(world, target_oid, skill);
}

/// The player landing through the stat context: stacking, the
/// `BuffInfo` lines, the expiry, icons, max vitals, the `onStart` hooks and the
/// stat broadcast. False when stacking refused the buff.
fn land_on_player(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    buff: ActiveBuff,
    abnormal_time_override: Option<i32>,
    permanent: bool,
    expires_at_tick: u64,
    stats_before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) -> bool {
    // A target missing any of the seven components can't hold a buff, which
    // is the same "didn't land" answer a refusal gives.
    let before = super::buff_message_rows(world, target_oid);
    let landed =
        crate::game_loop::stats::context::with_stat_ctx(world, target_oid, |ctx| ctx.apply(buff))
            .unwrap_or(false);
    // A refused buff (a same-type buff of equal/higher level is already up)
    // changes nothing — don't schedule its expiry (a stale `BuffExpire` on a
    // shared skill id would drop the surviving buff early) or rebroadcast.
    if !landed {
        return false;
    }
    // The `BuffInfo` lines: what stacking replaced or hid, "S1's effect
    // can be felt." for this one — not for a buff restored at login
    // (`applyEffects(…, instant = false, …)` hides its start message) —
    // and what came back into use. A buff landing hidden behind a higher
    // one says nothing: Java tells its bearer it was removed and then
    // that it can be felt, which is noise, not intent.
    super::notify_buff_list_change(
        world,
        target_oid,
        &before,
        Some((skill.id, caster_oid, abnormal_time_override.is_none())),
    );
    // `updateEffectList` → `recalculateStats`: a passive gated on what the
    // bearer now carries is re-read.
    crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, target_oid);
    // `HealOverTime.onStart`: a player's `HP_RECOVER` regeneration shows
    // its bar — `ExRegenMax(abnormalTime, ticks, power)`, the power raised
    // by a potion's positive `ADDITIONAL_POTION_HP / ticks`.
    for effect in &skill.effects {
        if let SkillEffect::HealOverTime { power, ticks } = effect
            && *ticks > 0
            && skill.abnormal_type == "HP_RECOVER"
        {
            let mut power = *power;
            let bonus = super::potion_bonus(
                world,
                target_oid,
                data::model::stats::Stat::AdditionalPotionHp,
                world.skill_item_potion,
            );
            if bonus > 0.0 {
                power += bonus / f64::from(*ticks);
            }
            if let Some(c) = crate::game_loop::helpers::client_for_player(world, target_oid) {
                crate::game_loop::helpers::send_to_client(
                    world,
                    c,
                    network::server_packets::ex_regen_max(skill.abnormal_time, *ticks, power),
                );
            }
        }
    }
    if !permanent {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: target_oid,
                skill_id: skill.id,
                effector_oid: caster_oid,
            },
        );
    }
    super::icons::update_effect_icons(world, target_oid);
    // Max HP/MP/CP live on a separate path from `recalculate_stats`; fold
    // the buff's MaxHp/MaxMp/MaxCp modifiers into them too (e.g. a +MP buff).
    recompute_max_vitals(world, target_oid);
    // `MaxHp`/`MaxMp`/`MaxCp`'s `heal`, a `continuousInstant`: run for a
    // cast (`applyEffects(…, instant = true, …)`), not for a buff restored
    // at login or onto a resummoned servitor, which pass their stored time.
    // `StealAbnormal` passes one too but applies instantly; it calls this
    // itself.
    if abnormal_time_override.is_none() {
        super::vitals::max_vital_heal(world, target_oid, skill);
    }
    super::control::start_effects(world, caster_oid, target_oid, skill);
    // `updateEffectList` → `recalculateStats(true)` →
    // `broadcastModifiedStats`: the blocks of the stats the buff moved, and
    // `CharInfo` to onlookers. A transformation is the exception: its
    // `onTransform` ends in a full `broadcastUserInfo()`, which carries the
    // new display id and the template's speeds.
    let transforms = skill.effects.iter().any(|e| {
        matches!(
            e,
            SkillEffect::Transform { .. } | SkillEffect::ChangeBody { .. }
        )
    });
    if transforms {
        crate::game_loop::character::player_info::broadcast_user_info(world, target_oid);
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world,
            target_oid,
            stats_before,
        );
    }
    // Java pushes the visual set only from `startAbnormalVisualEffect` /
    // `stopAbnormalVisualEffect`, i.e. only when the set actually changed —
    // not on every buff. A skill with no `<abnormalVisualEffect>` can't have
    // changed anything, so it sends nothing.
    if !skill.abnormal_visuals.is_empty() {
        refresh_abnormal_visuals(world, target_oid);
    }
    // `Transformation` landed: the `UserInfo`/`CharInfo` broadcast above
    // already carries the new display id, but the client also needs the
    // self-only `ExUserInfoAbnormalVisualEffect` (transform display id) and
    // a refreshed `SkillList` for the transform's granted skills to show up
    // — the two extras `admin::transforms::apply_transform`'s broadcast
    // sends on top of `broadcast_user_info`.
    if transforms {
        crate::game_loop::admin::transforms::refresh_transform_visuals(world, target_oid);
    }
    crate::game_loop::skills::limits::on_landed(world, target_oid, skill);
    true
}

/// Java `Player.restoreEffects` (buff half): re-apply the buffs a character was
/// carrying at logout, each with the remaining time that was stored — the
/// countdown resumes where it stopped rather than accounting for the time spent
/// offline, which is what makes an hour-long buff still an hour long after an
/// overnight logout.
///
/// Runs after the character is spawned, since applying a buff touches the live
/// stat/scheduler/packet paths. Each row goes through
/// [`apply_continuous_effects`] with the stored duration as Java's custom
/// `abnormalTime`, self-cast (`effector == effected`, matching Java's
/// `applyEffects(this, this, …)`), which also means the debuff resist roll is
/// skipped — a debuff that was up at logout comes back rather than getting a
/// second chance to be resisted.
///
/// A row whose skill no longer exists (datapack change, skill removed) is
/// dropped silently, like Java's `skill == null` continue.
///
/// Those a cancel had switched off (not Java) come first, so that they push no
/// working buff over the slot cap, and go off again for the time left.
pub(crate) fn restore_persisted_buffs(
    world: &mut World,
    object_id: i32,
    rows: &[data::model::rows::SkillBuffRow],
) {
    let (off, on) = rows
        .iter()
        .partition::<Vec<&data::model::rows::SkillBuffRow>, _>(|r| r.suppressed_secs > 0);
    for row in off.into_iter().chain(on) {
        let Some(skill) = skills::skill_by_id(world, row.skill_id, row.skill_level) else {
            continue;
        };
        let ran_out = row.remaining_time_secs == 0;
        apply_continuous_effects(
            world,
            object_id,
            object_id,
            &skill,
            Some(if ran_out { 1 } else { row.remaining_time_secs }),
        );
        if row.suppressed_secs > 0 {
            super::suppress::resume(world, object_id, skill.id, row.suppressed_secs, ran_out);
        }
    }
}

/// Push the creature's current abnormal-visual set to their **own** client
/// (`ExUserInfoAbnormalVisualEffect`). The set other people see rides on the
/// `CharInfo` that `broadcast_user_info` already sends; this is the self-facing
/// half, without which a stunned player sees no swirl on themselves.
pub(crate) fn refresh_abnormal_visuals(world: &World, object_id: i32) {
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, object_id);
    let invisible = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.hidden);
    let transform = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map_or(0, |p| p.transform_id);
    helpers::send_to_client(
        world,
        client_id,
        network::user_info::ex_user_info_abnormal_visual_effect(
            object_id, invisible, transform, &visuals,
        ),
    );
}

/// `Creature.stopFakeDeath` — get back up: tell every client to end the pose
/// and re-`Revive` the body (Java sends both, with a comment about a client
/// quirk that needs the second one).
///
/// Java also calls `setRecentFakeDeath(true)` here, starting the
/// `isRecentFakeDeath()` grace period during which mobs still ignore you.
/// **`PlayerFakeDeathUpProtection = 0` on this dist**, so that window is zero
/// seconds wide and the flag can never read true — not ported, matching the
/// `MP_BLOCK`/`MAX_MOMENTUM` precedent for config-disabled behaviour.
pub(crate) fn stop_fake_death(world: &mut World, object_id: i32) {
    crate::game_loop::character::sit_stand::broadcast_wait_type(
        world,
        object_id,
        server_packets::wait_type::STOP_FAKEDEATH,
    );
    let pkt = server_packets::revive(object_id);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}
