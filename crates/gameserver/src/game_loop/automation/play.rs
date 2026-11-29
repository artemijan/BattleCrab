//! Auto play — port of `taskmanagers/AutoPlayTaskManager` and the client's
//! auto-play window (`ExAutoPlaySetting`), gated on `General.ini`'s
//! `EnableAutoPlay`.
//!
//! The window sends its settings and the start/stop switch; the pool then
//! runs every 700 ms for each auto-player: keep at a live target, pick up
//! loot, or find the nearest target for the mode. A new target is handed to
//! the client with `ExAutoPlayDoMacro`, which runs the client's own attack
//! macro.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{client_for_player, is_alike_dead, is_dead, send_to_player};
use crate::game_loop::items::ground_items;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::model::Player;
use crate::model::components::combat::{AttackState, Casting, Intent};
use crate::model::components::commerce::GroundItem;
use crate::model::components::player::{AUTO_USE_SETTINGS, AutoPlaySettings, AutoUseSettings};
use crate::model::components::space::{Collision, Movement, Position};
use crate::model::npc::{Npc, NpcAi, NpcIntention};
use crate::network::server_packets;
use crate::world::World;
use commons::network::PacketReader;

/// Java's pool runs every 700 ms; the loop ticks at 100 ms.
pub(crate) const TICK_PERIOD: u64 = 7;
/// `AutoPlayTaskManager.IDLE_COUNT`'s threshold — passes doing nothing before
/// the player is nudged to a fresh spot.
const IDLE_LIMIT: u32 = 10;
/// Loot within this radius is picked up…
const PICKUP_RANGE: f64 = 200.0;
/// …and walked to from this far.
const PICKUP_REACH: f64 = 70.0;
/// The two target-scan radii (`isShortRange()`).
const SHORT_RANGE: f64 = 600.0;
const LONG_RANGE: f64 = 1400.0;
/// A creature this far above or below is skipped.
const MAX_Z_DIFF: i32 = 800;
/// A caster farther than this from its target walks toward it.
const CASTER_RANGE: f64 = 900.0;
/// The actions that switch the attacks on: auto attack, pet attack and
/// servitor attack.
const AUTO_ATTACK_ACTION: i32 = 2;
const PET_ATTACK_ACTION: i32 = 16;
const SUMMON_ATTACK_ACTION: i32 = 22;
/// Spoil and Sweeper.
const SPOIL: i32 = 254;
const SWEEPER: i32 = 42;

/// `ExAutoPlaySetting`: the window's settings and the start/stop switch.
/// The first one after a login restore is the client's disabled default
/// and is ignored.
pub(crate) fn handle_auto_play_setting(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = PacketReader::new(ex_body);
    let mut read = || -> Option<_> {
        Some((
            r.read_i16()?,
            r.read_u8()? == 1,
            r.read_u8()? == 1,
            r.read_i16()?,
            r.read_u8()? == 1,
            r.read_i32()?,
            r.read_i32()?,
            r.read_u8()? == 1,
            r.read_u8()?,
        ))
    };
    let Some((
        options,
        active,
        pickup,
        mode,
        short_range,
        potion,
        pet_potion,
        respectful,
        macro_index,
    )) = read()
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut s = settings(world, player);
    if s.resumed {
        s.resumed = false;
        store(world, player, s);
        return;
    }
    let echo = AutoPlaySettings {
        active,
        resumed: false,
        options: i32::from(options),
        pickup,
        respectful_hunting: respectful,
        short_range,
        next_target_mode: i32::from(mode),
        potion_percent: potion,
        pet_potion_percent: pet_potion,
    };
    send_to_player(
        world,
        player,
        server_packets::ex_auto_play_setting_send(&echo),
    );
    s.potion_percent = potion;
    store(world, player, s);
    if !world.cfg.auto_play.enabled {
        return;
    }
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::player::PlayerVariables>(&player)
    {
        v.set_int_list(
            AUTO_USE_SETTINGS,
            &[
                echo.options,
                i32::from(active),
                i32::from(pickup),
                echo.next_target_mode,
                i32::from(short_range),
                potion,
                i32::from(respectful),
                pet_potion,
                i32::from(macro_index),
            ],
        );
    }
    let s = AutoPlaySettings {
        active: s.active,
        resumed: s.resumed,
        ..echo
    };
    store(world, player, s);
    if active {
        start_auto_play(world, player);
    } else {
        stop_auto_play(world, player);
    }
}

/// `Player.restoreAutoSettings()` at enter world: the stored window, sent
/// back to the client, with auto play restarted only under `ResumeAutoPlay`.
pub(crate) fn restore_auto_settings(world: &mut World, player_oid: i32) {
    if !world.cfg.auto_play.enabled {
        return;
    }
    let list = world
        .objects
        .get_component::<crate::model::components::player::PlayerVariables>(&player_oid)
        .map(|v| v.get_int_list(AUTO_USE_SETTINGS))
        .unwrap_or_default();
    if list.len() < 7 {
        return;
    }
    let active = world.cfg.auto_play.resume && list[1] == 1;
    let restored = AutoPlaySettings {
        active,
        resumed: false,
        options: list[0],
        pickup: list[2] == 1,
        next_target_mode: list[3],
        short_range: list[4] == 1,
        potion_percent: list[5],
        respectful_hunting: list[6] == 1,
        pet_potion_percent: list.get(7).copied().unwrap_or(0),
    };
    store(
        world,
        player_oid,
        AutoPlaySettings {
            active: false,
            ..restored
        },
    );
    send_to_player(
        world,
        player_oid,
        server_packets::ex_auto_play_setting_send(&restored),
    );
    if active {
        start_auto_play(world, player_oid);
    }
    let mut s = settings(world, player_oid);
    s.resumed = true;
    store(world, player_oid, s);
}

/// `startAutoPlay`: join the pool, which ends spawn protection.
pub(crate) fn start_auto_play(world: &mut World, player_oid: i32) {
    let mut s = settings(world, player_oid);
    if s.active {
        return;
    }
    s.active = true;
    store(world, player_oid, s);
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::combat::spawn_protection::on_action_request(world, cid, player_oid);
    }
}

/// `stopAutoPlay`: leave the pool; the summons go back to their owner.
/// `setAutoPlaying(false)` drops an offline player's stored rows.
pub(crate) fn stop_auto_play(world: &mut World, player_oid: i32) {
    let mut s = settings(world, player_oid);
    if !s.active {
        return;
    }
    s.active = false;
    store(world, player_oid, s);
    if world.cfg.offline_play.restore_offliners
        && super::offline_play::is_offline_play(world, player_oid)
    {
        super::offline_play::remove_offline_play(world, player_oid);
    }
    if let Some(refs) = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&player_oid)
        .copied()
    {
        for summon in [refs.servitor, refs.pet].into_iter().flatten() {
            crate::game_loop::servitor::summon_stop(world, summon);
        }
    }
    world.auto_play_idle.remove(&player_oid);
}

/// The `Player` block that ends both pools after a teleport: auto play and
/// auto use stop, the client's window is switched off, and the auto-use
/// shortcuts are flagged again.
pub(crate) fn stop_and_send(world: &mut World, player_oid: i32) {
    stop_auto_play(world, player_oid);
    super::use_items::stop_auto_use_task(world, player_oid);
    let s = settings(world, player_oid);
    send_to_player(
        world,
        player_oid,
        server_packets::ex_auto_play_setting_send(&AutoPlaySettings { active: false, ..s }),
    );
    super::auto_shortcuts::restore_auto_shortcut_visual(world, player_oid);
}

/// `AutoPlayTaskManager.AutoPlay.run` — one pass over the pool. Java's
/// `!isOnline() || (isInOfflineMode() && !isOfflinePlay())` stop is a player
/// with no session: an offline shop. An offline player keeps one.
pub(crate) fn tick(world: &mut World) {
    let active: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| settings(world, *oid).active)
        .collect();
    for player_oid in active {
        if client_for_player(world, player_oid).is_none() || !world.cfg.auto_play.enabled {
            stop_auto_play(world, player_oid);
            continue;
        }
        run_for_player(world, player_oid);
    }
}

fn run_for_player(world: &mut World, player_oid: i32) {
    let busy = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.sitting)
        || world.objects.has_component::<Casting>(&player_oid);
    if busy {
        return;
    }
    let s = settings(world, player_oid);
    let mode = s.next_target_mode;

    if let Some(creature) =
        target::current(world, player_oid).filter(|&t| crate::game_loop::npc::is_creature(world, t))
    {
        if is_alike_dead(world, creature)
            || !is_target_mode_valid(world, mode, player_oid, creature)
        {
            if try_sweep(world, player_oid, creature) {
                return;
            }
            clear_target(world, player_oid);
        } else {
            let creature_target = target::current(world, creature);
            if creature_target.is_none_or(|t| t == player_oid) {
                keep_at_target(world, player_oid, creature);
                return;
            }
        }
    }

    world.auto_play_idle.remove(&player_oid);

    if s.pickup
        && crate::game_loop::stats::weight::is_inventory_under_90(world, player_oid, false)
        && try_pickup(world, player_oid)
    {
        return;
    }

    let Some(found) = find_target(world, player_oid, &s) else {
        return;
    };
    set_target(world, player_oid, found);
    if is_mage_caster(world, player_oid) {
        approach_as_caster(world, player_oid, found);
        return;
    }
    send_to_player(world, player_oid, server_packets::ex_auto_play_do_macro());
}

/// The Spoil branch of a dead target: with Spoil on auto use and Sweeper
/// known, walk to a corpse the player may sweep, then sweep it. Whether the
/// pass was spent.
fn try_sweep(world: &mut World, player_oid: i32, creature: i32) -> bool {
    let spoiler = world
        .objects
        .get_component::<Npc>(&creature)
        .filter(|_| is_monster(world, creature) && is_dead(world, creature))
        .map(|n| n.spoiler_object_id);
    let Some(spoiler) = spoiler else {
        return false;
    };
    let spoil_on = world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .is_some_and(|u| u.skills.contains(&SPOIL));
    let knows_sweeper = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&player_oid)
        .is_some_and(|b| b.0.contains_key(&SWEEPER));
    // `checkSpoilOwner(player, false)`.
    let owner = spoiler == player_oid
        || (spoiler != 0 && crate::game_loop::party::same_party(world, player_oid, spoiler));
    if !spoil_on || !knows_sweeper || !owner {
        return false;
    }
    let (Some(p), Some(t)) = (
        maybe_position(world, player_oid),
        maybe_position(world, creature),
    ) else {
        return false;
    };
    if distance_2d(&p, &t) > 40.0 {
        if !is_moving(world, player_oid) {
            move_to(world, player_oid, p, (t.x, t.y, t.z));
        }
        return true;
    }
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::skills::cast::use_magic(world, cid, player_oid, SWEEPER, false, false);
    }
    true
}

/// A live target that is ours (targeting us, or nobody): set the summons on
/// it, and keep attacking — or, for a caster, close the distance.
fn keep_at_target(world: &mut World, player_oid: i32, creature: i32) {
    let (Some(p), Some(t)) = (
        maybe_position(world, player_oid),
        maybe_position(world, creature),
    ) else {
        return;
    };
    if !world.geo.can_see_target(p.x, p.y, p.z, t.x, t.y, t.z) {
        clear_target(world, player_oid);
        return;
    }
    let actions = world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .map(|u| u.actions.clone())
        .unwrap_or_default();
    let attackable = target::is_auto_attackable(world, player_oid, creature);
    let refs = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&player_oid)
        .copied()
        .unwrap_or_default();
    // Pet attack, then servitor attack, each on its action; an offline
    // player's summons attack without it.
    let offline_play = super::offline_play::is_offline_play(world, player_oid);
    for (summon, action) in [
        (refs.pet, PET_ATTACK_ACTION),
        (refs.servitor, SUMMON_ATTACK_ACTION),
    ] {
        let Some(summon) = summon else {
            continue;
        };
        if (offline_play || actions.contains(&action))
            && attackable
            && summon_is_free(world, summon)
        {
            crate::game_loop::servitor::summon_set_attack(world, summon, creature);
        }
    }

    if is_mage_caster(world, player_oid) {
        approach_as_caster(world, player_oid, creature);
        return;
    }
    let attacking = world
        .objects
        .get_component::<AttackState>(&player_oid)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    if attacking
        || world.objects.has_component::<Casting>(&player_oid)
        || is_moving(world, player_oid)
        || crate::game_loop::skills::abnormal::is_disabled(world, player_oid)
    {
        return;
    }
    let intends_attack = matches!(
        world.objects.get_component::<Intent>(&player_oid),
        Some(Intent(crate::model::PlayerIntent::Attack { .. }))
    );
    if !intends_attack {
        if attackable {
            attack(world, player_oid, creature);
        }
        return;
    }
    // Re-submitting the same attack revalidates a stalled move to target.
    attack(world, player_oid, creature);
    let attacking = world
        .objects
        .get_component::<AttackState>(&player_oid)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    if attacking
        || world.objects.has_component::<Casting>(&player_oid)
        || is_moving(world, player_oid)
    {
        world.auto_play_idle.remove(&player_oid);
        return;
    }
    if crate::game_loop::combat::ranged::equipped_weapon_type(world, player_oid).is_none() {
        return;
    }
    let idle = world.auto_play_idle.get(&player_oid).copied().unwrap_or(0);
    if idle > IDLE_LIMIT {
        nudge(world, player_oid, creature);
        world.auto_play_idle.remove(&player_oid);
    } else {
        world.auto_play_idle.insert(player_oid, idle + 1);
    }
}

/// A pet or servitor that may be sent at the target: not moving, not
/// disabled, and not already attacking or casting.
fn summon_is_free(world: &World, summon: i32) -> bool {
    !is_moving(world, summon)
        && !crate::game_loop::skills::abnormal::is_disabled(world, summon)
        && !world.objects.has_component::<Casting>(&summon)
        && world
            .objects
            .get_component::<NpcAi>(&summon)
            .is_some_and(|ai| ai.intention != NpcIntention::Attack)
}

/// `isMageCaster`: with `AutoPlayAttackAction` the Auto Attack action is the
/// switch; otherwise any mage class but an Orc's.
fn is_mage_caster(world: &World, player_oid: i32) -> bool {
    if world.cfg.auto_play.attack_action {
        return !world
            .objects
            .get_component::<AutoUseSettings>(&player_oid)
            .is_some_and(|u| u.actions.contains(&AUTO_ATTACK_ACTION));
    }
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| {
            crate::model::class_names::is_mage(p.class_id)
                && p.race != crate::enums::Race::Orc as i32
        })
}

/// A caster out of range walks to the target rather than casting at it from
/// where it stands.
fn approach_as_caster(world: &mut World, player_oid: i32, creature: i32) {
    let (Some(p), Some(t)) = (
        maybe_position(world, player_oid),
        maybe_position(world, creature),
    ) else {
        return;
    };
    if distance_2d(&p, &t) > CASTER_RANGE
        && !is_moving(world, player_oid)
        && !crate::game_loop::skills::abnormal::is_disabled(world, player_oid)
    {
        move_to(world, player_oid, p, (t.x, t.y, t.z));
    }
}

/// Java's reposition after `IDLE_LIMIT` idle passes. `calculateHeadingFrom`
/// gives a heading in client units (0–65535), which Java then hands to
/// `Math.toRadians` as if it were degrees; the point is reproduced as Java
/// computes it. A ranged weapon steps from the player, a melee one from the
/// target.
fn nudge(world: &mut World, player_oid: i32, creature: i32) {
    let (Some(p), Some(t)) = (
        maybe_position(world, player_oid),
        maybe_position(world, creature),
    ) else {
        return;
    };
    let ranged = crate::game_loop::combat::ranged::equipped_weapon_type(world, player_oid)
        .is_some_and(crate::data::item_data::kinds::WeaponType::is_ranged);
    let radius = |oid: i32| {
        world
            .objects
            .get_component::<Collision>(&oid)
            .map_or(0.0, |c| c.radius)
    };
    let mut degrees = f64::from(t.y - p.y)
        .atan2(f64::from(t.x - p.x))
        .to_degrees();
    if degrees < 0.0 {
        degrees += 360.0;
    }
    let heading = (degrees * 182.044444444) as i32;
    let radian = f64::from(heading).to_radians();
    let course = 180f64.to_radians();
    let distance = if ranged {
        radius(player_oid)
    } else {
        radius(player_oid) + radius(creature)
    } * 2.0;
    let angle = std::f64::consts::PI + radian + course;
    let (x1, y1) = (
        (angle.cos() * distance) as i32,
        (angle.sin() * distance) as i32,
    );
    let dest = if ranged {
        (p.x + x1, p.y + y1, p.z)
    } else {
        (t.x + x1, t.y + y1, p.z)
    };
    move_to(world, player_oid, p, dest);
}

/// The first ground item in `PICKUP_RANGE` the player can act on: a far one
/// to walk to (whoever owns it), or a close one that is theirs to take.
/// Whether the pass was spent.
fn try_pickup(world: &mut World, player_oid: i32) -> bool {
    let (Some(pos), Some(region)) = (
        maybe_position(world, player_oid),
        region_cell_of(world, player_oid),
    ) else {
        return false;
    };
    let ignored = &world.cfg.auto_play.ignored_pickup_items;
    let found = world
        .ground_items_visible_from(region)
        .into_iter()
        .find_map(|oid| {
            let g = world.objects.get_component::<GroundItem>(&oid)?;
            let ipos = *world.objects.get_component::<Position>(&oid)?;
            let d = distance_2d(&pos, &ipos);
            if d > PICKUP_RANGE
                || ignored.contains(&g.item_id)
                || !world
                    .geo
                    .can_move_to_target(pos.x, pos.y, pos.z, ipos.x, ipos.y, ipos.z)
            {
                return None;
            }
            let eligible = d > PICKUP_REACH || g.owner_id == 0 || g.owner_id == player_oid;
            eligible.then_some((oid, ipos, d))
        });
    let Some((item_oid, ipos, d)) = found else {
        return false;
    };
    if d > PICKUP_REACH {
        if !is_moving(world, player_oid) {
            move_to(world, player_oid, pos, (ipos.x, ipos.y, ipos.z));
        }
        return true;
    }
    if let Some(cid) = client_for_player(world, player_oid) {
        ground_items::pickup_ground_item(world, cid, player_oid, item_oid);
    }
    true
}

/// The next target: under `AssistLeader` a party member takes the leader's
/// (or follows the leader while there is none); otherwise the nearest
/// creature the mode allows, within 600 or 1400.
fn find_target(world: &mut World, player_oid: i32, s: &AutoPlaySettings) -> Option<i32> {
    let leader = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&player_oid)
        .and_then(|r| world.parties.get(&r.0))
        .map(|party| party.leader());
    if world.cfg.auto_play.assist_leader
        && let Some(leader) = leader
        && leader != player_oid
        && !is_dead(world, leader)
    {
        return leader_target(world, player_oid, leader);
    }
    let pos = maybe_position(world, player_oid)?;
    let region = region_cell_of(world, player_oid)?;
    let mode = s.next_target_mode;
    let range = if s.short_range && mode != 2 && mode != 4 {
        SHORT_RANGE
    } else {
        LONG_RANGE
    };
    let servitor = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&player_oid)
        .and_then(|r| r.servitor);
    let candidates: Vec<i32> = world
        .npcs_visible_from(region)
        .into_iter()
        .chain(world.players_visible_from(region))
        .filter(|&oid| oid != player_oid)
        .collect();
    let mut best: Option<(i32, f64)> = None;
    for other in candidates {
        if is_alike_dead(world, other) {
            continue;
        }
        let Some(opos) = maybe_position(world, other) else {
            continue;
        };
        let d = distance_2d(&pos, &opos);
        if d > range {
            continue;
        }
        if s.respectful_hunting
            && !crate::game_loop::helpers::is_playable(world, other)
            && target::current(world, other).is_some_and(|t| t != player_oid && Some(t) != servitor)
        {
            continue;
        }
        if !is_target_mode_valid(world, mode, player_oid, other) {
            continue;
        }
        if (pos.z - opos.z).abs() >= MAX_Z_DIFF
            || !world
                .geo
                .can_see_target(pos.x, pos.y, pos.z, opos.x, opos.y, opos.z)
            || !world
                .geo
                .can_move_to_target(pos.x, pos.y, pos.z, opos.x, opos.y, opos.z)
        {
            continue;
        }
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((other, d));
        }
    }
    best.map(|(oid, _)| oid)
}

/// `AssistLeader` with a leader in range: an attackable target of theirs, or
/// one outside the party; without one, follow the leader. The port has no
/// player follow intention, so following is a walk to where they stand.
fn leader_target(world: &mut World, player_oid: i32, leader: i32) -> Option<i32> {
    let (p, l) = (
        maybe_position(world, player_oid)?,
        maybe_position(world, leader)?,
    );
    let range = f64::from(world.cfg.character.alt_party_range * 2);
    if crate::geo::distance::dist3d_xyz(p.x, p.y, p.z, l.x, l.y, l.z) >= range {
        return None;
    }
    if let Some(t) = target::current(world, leader) {
        let attackable_npc = world.objects.has_component::<Npc>(&t) && is_attackable(world, t);
        let outsider = world.objects.has_component::<Player>(&t)
            && !crate::game_loop::party::same_party(world, leader, t);
        if attackable_npc || outsider {
            return Some(t);
        }
    }
    if !is_moving(world, player_oid)
        && !crate::game_loop::skills::abnormal::is_disabled(world, player_oid)
    {
        move_to(world, player_oid, p, (l.x, l.y, l.z));
    }
    None
}

/// `isTargetModeValid`: 0 any, 1 monster, 2 characters, 3 NPC, 4
/// counterattack. An untargetable creature, or an NPC that is invulnerable or
/// shows no name, is never valid.
fn is_target_mode_valid(world: &World, mode: i32, player_oid: i32, creature: i32) -> bool {
    let template = crate::game_loop::npc::npc_template(world, creature);
    if let Some(t) = template
        && (!t.targetable
            || !t.show_name
            || crate::game_loop::combat::damage_message::is_invul(world, creature))
    {
        return false;
    }
    let is_npc = template.is_some();
    let monster = is_monster(world, creature);
    let playable = crate::game_loop::helpers::is_playable(world, creature);
    let in_peace = || {
        crate::game_loop::space::zones::has_zone_flag(
            world,
            creature,
            crate::data::zone_data::ZoneKind::Peace,
        )
    };
    let attackable = || target::is_auto_attackable(world, player_oid, creature);
    match mode {
        1 => monster && !crate::game_loop::npc::is_raid_npc(world, creature) && attackable(),
        2 => playable && attackable(),
        3 => is_npc && !monster && !in_peace(),
        // Counterattack: any monster, or a player targeting us under
        // Einhasad's overseeing (level 1 and up).
        4 => {
            monster
                || (world
                    .objects
                    .get_component::<Player>(&creature)
                    .is_some_and(|p| p.einhasad_overseeing_level >= 1)
                    && target::current(world, creature) == Some(player_oid))
        }
        _ => (is_npc && !in_peace()) || (playable && attackable()),
    }
}

/// `isMonster()`: a `Monster`-family NPC.
fn is_monster(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.is_monster())
}

/// `isAttackable()`: an NPC of an `Attackable` type.
fn is_attackable(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.is_attackable_class())
}

fn is_moving(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Movement>(&oid)
}

/// Walk to a point through the ordinary move path (Java
/// `setIntentionMoveTo`), pathfinding left to the mover as for a click.
fn move_to(world: &mut World, player_oid: i32, from: Position, dest: (i32, i32, i32)) {
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::space::position::start_move(world, cid, player_oid, from, dest, None);
    }
}

fn distance_2d(a: &Position, b: &Position) -> f64 {
    let (dx, dy) = ((a.x - b.x) as f64, (a.y - b.y) as f64);
    (dx * dx + dy * dy).sqrt()
}

fn set_target(world: &mut World, player_oid: i32, target: i32) {
    if let Some(cid) = client_for_player(world, player_oid) {
        target::set_target(world, cid, player_oid, Some(target));
    }
}

fn clear_target(world: &mut World, player_oid: i32) {
    if let Some(cid) = client_for_player(world, player_oid) {
        target::set_target(world, cid, player_oid, None);
    }
}

fn attack(world: &mut World, player_oid: i32, target: i32) {
    if let Some(cid) = client_for_player(world, player_oid) {
        crate::game_loop::combat::start_attack_intent(world, cid, player_oid, target);
    }
}

pub(crate) fn settings(world: &World, player_oid: i32) -> AutoPlaySettings {
    world
        .objects
        .get_component::<AutoPlaySettings>(&player_oid)
        .copied()
        .unwrap_or_default()
}

fn store(world: &mut World, player_oid: i32, s: AutoPlaySettings) {
    world.objects.add_components(&player_oid, s);
}

/// Drop a player from the loops' bookkeeping on logout.
pub(crate) fn remove(world: &mut World, player_oid: i32) {
    world.auto_play_idle.remove(&player_oid);
    world.auto_use_players.remove(&player_oid);
}
