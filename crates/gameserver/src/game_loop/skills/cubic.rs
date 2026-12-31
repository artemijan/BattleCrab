//! A cubic is not a world object: it lives on the player as a `Cubics`
//! component, and others see only its id in `CharInfo`.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::distance::{within_2d, within_3d};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::cubic_data::{CubicSkill, CubicTargetType, CubicTemplate};
use data::model::components::space::Position;
use data::model::components::stats::Vitals;

fn max_cubics(world: &World, owner_oid: i32) -> usize {
    use data::model::stats::Stat;
    let allowed = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&owner_oid)
        .map_or(1.0, |mods| {
            (1.0 + mods.add.get(&Stat::MaxCubic).copied().unwrap_or(0.0))
                * mods.mul.get(&Stat::MaxCubic).copied().unwrap_or(1.0)
        });
    // A fraction allows one more.
    allowed.ceil().to_usize()
}

#[derive(Debug, Clone, Copy)]
pub struct ActiveCubic {
    pub id: i32,
    pub level: i32,
    #[allow(dead_code)]
    pub slot: i32,
    pub given_by_other: bool,
    /// The cubic, not its owner, is the caster, so damage scales off its own
    /// m.atk. Its entity has no `Npc`, `Player`, `RegionCell` or `Movement`, so
    /// it stays invisible to visibility, targeting and AI.
    pub caster_oid: i32,
    pub expires_at_tick: u64,
}

#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct Cubics(pub Vec<ActiveCubic>);

impl Cubics {
    pub fn ids(&self) -> Vec<i32> {
        self.0.iter().map(|c| c.id).collect()
    }
}

/// Re-summoning is refused when the existing cubic has a higher level.
/// `source_oid` is who cast the summoning skill.
pub(crate) fn summon_cubic(
    world: &mut World,
    source_oid: i32,
    owner_oid: i32,
    cubic_id: i32,
    cubic_level: i32,
) {
    if cubic_id < 0 {
        return;
    }
    let Some(mounted) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(data::model::Player::is_mounted)
    else {
        return;
    };
    if mounted
        || crate::game_loop::helpers::is_alike_dead(world, owner_oid)
        || crate::game_loop::space::observation::is_observing(world, owner_oid)
        || crate::game_loop::olympiad::is_observing(world, owner_oid)
    {
        return;
    }
    let Some(template) = world.data.cubic_data.get(cubic_id, cubic_level).cloned() else {
        return;
    };

    let existing = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).copied());
    if let Some(old) = existing {
        if old.level > cubic_level {
            return;
        }
        remove_cubic(world, owner_oid, cubic_id);
    } else {
        let count = world
            .objects
            .get_component::<Cubics>(&owner_oid)
            .map_or(0, |c| c.0.len());
        if count > 0 && count >= max_cubics(world, owner_oid) {
            let pick = world.roll_index(count);
            let victim = world
                .objects
                .get_component::<Cubics>(&owner_oid)
                .and_then(|c| c.0.get(pick).map(|c| c.id));
            if let Some(v) = victim {
                remove_cubic(world, owner_oid, v);
            }
        }
    }

    let Some(caster_oid) = spawn_cubic_caster(world, owner_oid, &template) else {
        return;
    };
    let active = ActiveCubic {
        id: cubic_id,
        level: cubic_level,
        slot: template.slot,
        given_by_other: source_oid != owner_oid,
        caster_oid,
        expires_at_tick: world.tick + template.duration.to_u64() * TICKS_PER_SECOND,
    };
    if world.objects.get_component::<Cubics>(&owner_oid).is_none() {
        world.objects.add_components(&owner_oid, Cubics::default());
    }
    if let Some(c) = world.objects.get_component_mut::<Cubics>(&owner_oid) {
        c.0.push(active);
    }

    // The cubic acts on the tick it is summoned.
    schedule_action(world, owner_oid, cubic_id, world.tick);
    broadcast_cubic_change(world, owner_oid);
}

fn schedule_action(world: &mut World, owner_oid: i32, cubic_id: i32, at_tick: u64) {
    world.scheduler.schedule(
        at_tick,
        crate::game_loop::scheduler::ScheduledTask::CubicAction {
            owner_oid,
            cubic_id,
        },
    );
}

/// The template's `power` is ten times the base attack.
fn spawn_cubic_caster(world: &mut World, owner_oid: i32, template: &CubicTemplate) -> Option<i32> {
    let oid = world.alloc_object_id()?;
    let atk = template.power / 10.0;
    let mut stats = data::model::components::stats::CombatStats::default();
    stats.p_atk = atk;
    stats.m_atk = atk;
    // `spawn` first: `add_components` silently does nothing on an unknown id.
    world.objects.spawn(oid, stats);
    // Without the level link every cast is resisted.
    world.objects.add_components(
        &oid,
        data::model::components::summons::CubicOf {
            owner_object_id: owner_oid,
        },
    );
    // The damage path reads the caster's vitals, so they must be alive.
    world.objects.add_components(&oid, Vitals::hp_full(1, 1));
    if let Some(pos) = maybe_position(world, owner_oid) {
        world.objects.add_components(&oid, pos);
    }
    Some(oid)
}

pub(crate) fn remove_cubic(world: &mut World, owner_oid: i32, cubic_id: i32) {
    let caster = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).map(|c| c.caster_oid));
    if let Some(c) = world.objects.get_component_mut::<Cubics>(&owner_oid) {
        c.0.retain(|c| c.id != cubic_id);
    }
    if let Some(caster) = caster {
        world.objects.despawn(&caster);
    }
    broadcast_cubic_change(world, owner_oid);
}

pub(crate) fn stop_cubics(world: &mut World, owner_oid: i32) {
    stop_cubics_where(world, owner_oid, |_| true);
}

pub(crate) fn stop_cubics_by_others(world: &mut World, owner_oid: i32) {
    stop_cubics_where(world, owner_oid, |c| c.given_by_other);
}

fn stop_cubics_where(world: &mut World, owner_oid: i32, stops: impl Fn(&ActiveCubic) -> bool) {
    let ids: Vec<i32> = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .map_or_default(|c| c.0.iter().filter(|c| stops(c)).map(|c| c.id).collect());
    for id in ids {
        remove_cubic(world, owner_oid, id);
    }
}

pub(crate) fn on_owner_leave_world(world: &mut World, owner_oid: i32) {
    let casters: Vec<i32> = world
        .objects
        .get_component_mut::<Cubics>(&owner_oid)
        .map_or_default(|c| c.0.drain(..).map(|c| c.caster_oid).collect());
    for caster in casters {
        world.objects.despawn(&caster);
    }
}

/// The last action is pulled forward to the expiry tick, so the cubic leaves on
/// time.
pub(crate) fn handle_cubic_action(world: &mut World, owner_oid: i32, cubic_id: i32) {
    let Some(active) = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .and_then(|c| c.0.iter().find(|c| c.id == cubic_id).copied())
    else {
        return;
    };
    if is_dead(world, owner_oid) || world.tick >= active.expires_at_tick {
        remove_cubic(world, owner_oid, cubic_id);
        return;
    }
    let Some(template) = world.data.cubic_data.get(cubic_id, active.level).cloned() else {
        return;
    };

    match template.target_type {
        CubicTargetType::Target => {
            action_to_current_target(world, owner_oid, active.caster_oid, &template);
        }
        CubicTargetType::BySkill => {
            action_to_target_by_skill(world, owner_oid, active.caster_oid, &template);
        }
        CubicTargetType::Heal => action_heal(world, owner_oid, active.caster_oid, &template),
        CubicTargetType::Master => {
            if let Some(skill) = choose_skill(world, &template) {
                try_to_use_skill(
                    world,
                    owner_oid,
                    active.caster_oid,
                    owner_oid,
                    &template,
                    &skill,
                );
            }
        }
    }

    let next = world.tick + template.delay.max(1).to_u64() * TICKS_PER_SECOND;
    schedule_action(world, owner_oid, cubic_id, next.min(active.expires_at_tick));
}

fn action_to_current_target(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    template: &CubicTemplate,
) {
    let skill = choose_skill(world, template);
    if let (Some(skill), Some(target)) = (skill, target::current(world, owner_oid)) {
        try_to_use_skill(world, owner_oid, caster_oid, target, template, &skill);
    }
}

fn action_to_target_by_skill(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    template: &CubicTemplate,
) {
    let Some(skill) = choose_skill(world, template) else {
        return;
    };
    match skill.target_type.unwrap_or(CubicTargetType::Target) {
        CubicTargetType::Master => {
            try_to_use_skill(world, owner_oid, caster_oid, owner_oid, template, &skill);
        }
        CubicTargetType::Heal => action_heal(world, owner_oid, caster_oid, template),
        CubicTargetType::BySkill => {}
        CubicTargetType::Target => {
            if let Some(target) = target::current(world, owner_oid) {
                try_to_use_skill(world, owner_oid, caster_oid, target, template, &skill);
            }
        }
    }
}

/// A skill that does not aim at the master goes through the owner's target
/// rules, so a cubic never strikes a friendly player or Folk NPC.
fn try_to_use_skill(
    world: &mut World,
    owner_oid: i32,
    caster_oid: i32,
    selected: i32,
    template: &CubicTemplate,
    cubic_skill: &CubicSkill,
) {
    let at_master = template.target_type == CubicTargetType::Master
        || (template.target_type == CubicTargetType::BySkill
            && cubic_skill.target_type == Some(CubicTargetType::Master));
    let target = if at_master {
        Some(selected)
    } else {
        skill_by_id(world, cubic_skill.skill_id, cubic_skill.skill_level).and_then(|skill| {
            crate::game_loop::skills::cast::target::resolve_handler_target(
                world,
                owner_oid,
                selected,
                skill.target_type,
                &skill,
                false,
            )
        })
    };
    let Some(target) = target else {
        return;
    };
    if !cubic_skill.can_use_on_static_objects
        && world
            .objects
            .has_component::<data::model::door::Door>(&target)
    {
        return;
    }
    if template_conditions_ok(world, owner_oid, target, template)
        && skill_conditions_ok(world, owner_oid, target, cubic_skill)
        && world.roll(100) < cubic_skill.success_rate
    {
        cast(world, owner_oid, caster_oid, target, cubic_skill);
    }
}

/// One `triggerRate` roll is walked over every skill, so a failed `successRate`
/// hands over to the next. The heal chance is `1 - hp share`.
fn action_heal(world: &mut World, owner_oid: i32, caster_oid: i32, template: &CubicTemplate) {
    let roll = world.roll(100);
    let mut cumulative = 0;
    for skill in &template.skills {
        cumulative += skill.trigger_rate;
        if cumulative <= roll || world.roll(100) >= skill.success_rate {
            continue;
        }
        let Some(target) = heal_target(world, owner_oid, template, skill) else {
            continue;
        };
        let share = crate::game_loop::helpers::hp_fraction(world, target).unwrap_or(0.0);
        if world.roll_f64() > share {
            cast(world, owner_oid, caster_oid, target, skill);
        }
        return;
    }
}

fn template_conditions_ok(
    world: &World,
    owner_oid: i32,
    target: i32,
    template: &CubicTemplate,
) -> bool {
    conditions_ok(
        world,
        owner_oid,
        target,
        template.hp_condition,
        template.range,
        template.health_percent,
    )
}

fn skill_conditions_ok(world: &World, owner_oid: i32, target: i32, skill: &CubicSkill) -> bool {
    (crate::game_loop::skills::instant::magic::has_debuff(world, target) || !skill.target_debuff)
        && conditions_ok(
            world,
            owner_oid,
            target,
            skill.hp_condition,
            skill.range,
            skill.health_percent,
        )
}

fn conditions_ok(
    world: &World,
    owner_oid: i32,
    target: i32,
    hp: Option<data::cubic_data::HpCondition>,
    range: Option<i32>,
    health: Option<(i32, i32)>,
) -> bool {
    let pct = crate::game_loop::helpers::current_hp_percent(world, target);
    hp.is_none_or(|c| {
        if c.greater {
            pct > c.percent
        } else {
            pct < c.percent
        }
    }) && range.is_none_or(|range| within_2d(world, owner_oid, target, f64::from(range)))
        && health.is_none_or(|(min, max)| pct > min && pct < max)
}

/// The `triggerRate` weights are shares of 100, not independent rolls.
fn choose_skill(world: &mut World, template: &CubicTemplate) -> Option<CubicSkill> {
    let roll = world.roll(100);
    let mut cumulative = 0;
    for s in &template.skills {
        cumulative += s.trigger_rate;
        if cumulative > roll {
            return Some(s.clone());
        }
    }
    None
}

/// The most wounded wins, the first on a tie; the dead are skipped so a fallen
/// member does not starve the living.
fn heal_target(
    world: &World,
    owner_oid: i32,
    template: &CubicTemplate,
    skill: &CubicSkill,
) -> Option<i32> {
    let mut candidates = Vec::new();
    if let Some(data::model::components::social::PartyRef(pid)) = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&owner_oid)
        .copied()
        && let Some(party) = world.parties.get(&pid)
    {
        let range = f64::from(world.cfg.character.alt_party_range);
        for &member in &party.members {
            if member != owner_oid {
                candidates.push(member);
            }
            candidates.extend(crate::game_loop::servitor::summons_of(world, member));
        }
        candidates.retain(|&oid| within_3d(world, owner_oid, oid, range));
    } else {
        candidates.extend(crate::game_loop::servitor::summons_of(world, owner_oid));
    }
    candidates.push(owner_oid);
    candidates
        .into_iter()
        .filter(|oid| !is_dead(world, *oid))
        .filter(|oid| {
            template_conditions_ok(world, owner_oid, *oid, template)
                && skill_conditions_ok(world, owner_oid, *oid, skill)
        })
        .min_by_key(|oid| crate::game_loop::helpers::current_hp_percent(world, *oid))
}

/// The animation is broadcast from the owner (the cubic has no visible object),
/// and the owner takes the reuse.
fn cast(world: &mut World, owner_oid: i32, caster_oid: i32, target: i32, cubic_skill: &CubicSkill) {
    let Some(skill) = skill_by_id(world, cubic_skill.skill_id, cubic_skill.skill_level) else {
        return;
    };
    if crate::game_loop::skills::cast::has_skill_reuse(world, owner_oid, &skill) {
        return;
    }
    let target_pos = maybe_position(world, target);
    if let (Some(caster), Some(pos), Some(tp)) = (
        world
            .objects
            .get_component::<data::model::Player>(&owner_oid),
        maybe_position(world, owner_oid),
        target_pos,
    ) {
        let pkt = network::server_packets::magic_skill_use(
            caster,
            &pos,
            (target, tp.x, tp.y, tp.z),
            world
                .objects
                .get_component::<data::model::components::space::GroundSkillTarget>(&owner_oid)
                .map(|g| (g.x, g.y, g.z)),
            skill.id,
            skill.level,
            skill.hit_time,
            skill.reuse_delay_group,
            skill.reuse_delay,
        );
        broadcast::broadcast_including_self(world, owner_oid, &pkt);
    }
    if let Some(pos) = maybe_position(world, owner_oid)
        && let Some(p) = world.objects.get_component_mut::<Position>(&caster_oid)
    {
        *p = pos;
    }
    crate::game_loop::skills::effects::apply_skill_effects(world, caster_oid, target, &skill);
    if skill.reuse_delay > 0 {
        crate::game_loop::skills::cast::add_time_stamp(world, owner_oid, &skill, skill.reuse_delay);
    }
}

fn broadcast_cubic_change(world: &mut World, owner_oid: i32) {
    send_user_info_cubic(world, owner_oid);
    crate::game_loop::space::visibility::refresh_char_info(world, owner_oid);
}

pub(crate) fn send_user_info_cubic(world: &World, owner_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, owner_oid) else {
        return;
    };
    let cubic_ids = world
        .objects
        .get_component::<Cubics>(&owner_oid)
        .map_or_default(Cubics::ids);
    let agathion_id = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map_or(0, |p| p.agathion_id);
    let packet = network::user_info::ex_user_info_cubic(owner_oid, &cubic_ids, agathion_id);
    crate::game_loop::helpers::send_to_client(world, client_id, packet);
}

fn set_agathion(world: &mut World, player_oid: i32, npc_id: i32) -> bool {
    match world
        .objects
        .get_component_mut::<data::model::Player>(&player_oid)
    {
        Some(p) => {
            p.agathion_id = npc_id;
            true
        }
        None => false,
    }
}

pub(crate) fn summon_agathion(world: &mut World, player_oid: i32, npc_id: i32) {
    if set_agathion(world, player_oid, npc_id) {
        broadcast_cubic_change(world, player_oid);
        crate::game_loop::quests::notify_agathion(world, player_oid, npc_id, true);
    }
}

pub(crate) fn unsummon_agathion(world: &mut World, player_oid: i32) {
    let out = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .map_or(0, |p| p.agathion_id);
    if out > 0 && set_agathion(world, player_oid, 0) {
        broadcast_cubic_change(world, player_oid);
        crate::game_loop::quests::notify_agathion(world, player_oid, out, false);
    }
}

pub(crate) fn clear_agathion(world: &mut World, player_oid: i32) {
    set_agathion(world, player_oid, 0);
}
