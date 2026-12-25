//! Beleth and the Wormhole that leads to him — port of
//! `dist/game/data/scripts/ai/bosses/Beleth/`, a grand boss of the open world.
//! Five minutes after the first player is in his chamber he shows himself,
//! then thirty-two of his likenesses fill the hall. One of them is the right
//! one: its death takes the others away. After the fifth, Beleth himself comes.
//!
//! F232. The fight was called off a quarter of an hour after it began, struck
//! or not: no blow was ever noted. A fight called off left the way in shut for
//! the rest of the server's run, and what was still to come of it came into the
//! next one. The statuses were a row of their own, so the administrator's page
//! showed a dead Beleth as fighting. Whoever left during a scene stayed
//! spellbound, and an administrator lost their own protection in it. The
//! priestess answered with the coffin's page, and gave its ring. Too many at
//! the Wormhole were told that they were too few.

use crate::game_loop::grand_boss;
use crate::game_loop::helpers::read_htm_for;
use crate::game_loop::helpers::{instance_of, is_dead, send_to_player, update_admin_flags};
use crate::game_loop::npc::bosses::grand_boss::{BELETH, BELETH_CHAMBER};
use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::players_in_zone;
use crate::geo::distance::within_2d;
use crate::model::components::combat::{Casting, Immobilized, SkillsDisabled};
use crate::model::components::player::AdminFlags;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets as sp;
use crate::world::World;

const LIKENESS: i32 = 29119;
const STONE_COFFIN: i32 = 32470;
const PRIESTESS: i32 = 29128;
const WHIRLPOOL: i32 = 29125;
const WORMHOLE: i32 = 33901;
const CAMERA_1: i32 = 29120;
const CAMERA_2: i32 = 29121;
const CAMERA_3: i32 = 29122;
const CAMERA_4: i32 = 29123;

/// Everything a fight brings; the priestess and the coffin stay until the next.
const FIGHT: [i32; 7] = [
    BELETH, LIKENESS, WHIRLPOOL, CAMERA_1, CAMERA_2, CAMERA_3, CAMERA_4,
];

const ENTRY_DOOR: i32 = 20_240_001;
/// Both stand between the hall and the coffin. The first shuts itself again,
/// the second is open by its data.
const INNER_DOORS: [i32; 2] = [20_240_002, 20_240_003];

const ENTRANCE: (i32, i32, i32) = (16_327, 209_228, -9357);
const SHOWN_AT: (i32, i32, i32, i32) = (16_323, 213_059, -9357, 49_152);
const CENTER: (i32, i32, i32, i32) = (16_323, 213_170, -9357, 49_152);
const COFFIN_PLACE: (i32, i32, i32, i32) = (12_470, 215_607, -9381, 49_152);

const BLEED: (i32, i32) = (5495, 1);
const FIREBALL: (i32, i32) = (5496, 1);
const HORN_OF_RISING: (i32, i32) = (5497, 1);
const LIGHTNING: (i32, i32) = (5499, 1);
/// Only shown.
const SUMMONING: i32 = 5532;
const SELF_DESTRUCTION: i32 = 5533;

const RING: i32 = 10_314;
/// Who may take the ring, kept over a restart (F270).
const HEIR_VAR: &str = "BelethRingHeir";

/// `grandboss_data`'s statuses of the bosses with four.
const WAITING: i32 = 1;
const FIGHTING: i32 = 2;

const LIKENESSES_TO_KILL: i32 = 5;
const WAVE_MS: u64 = 60_000;
const WATCH_MS: u64 = 60_000;
/// A quarter of an hour without a blow ends the fight, in ticks.
const UNSTRUCK_TICKS: u64 = 9000;

const SCENE: &str = "SCENE";
const WAVE: &str = "WAVE";
const FELLED: &str = "FELLED";
const WATCH: &str = "CHECK_ATTACK";
const AFTER_CAST: &str = "AFTER_CAST";
const CHASED: &str = "CAST";

/// Java's `SPAWN24`, the last of the first scene.
const CURTAIN: i32 = 24;
/// The second scene runs from here to `SPAWN31`.
const FALL: i32 = 26;
const END: i32 = 31;

/// What lasts from one moment of Beleth's chamber to the next.
#[derive(Debug, Clone, Default)]
pub struct Chamber {
    /// The step of the scene going on, 0 while there is none.
    scene: i32,
    /// How many right ones have fallen.
    killed: i32,
    /// The right one of those there now.
    pub(crate) right: i32,
    /// The tick of the last blow.
    struck: u64,
    /// Who may take the ring.
    pub(crate) heir: i32,
    /// Whom the scene holds, and whether they were invulnerable before.
    held: Vec<(i32, bool)>,
}

/// The eye's npc, then `SpecialCamera`'s force, two angles, time, duration,
/// turn, rise, wide screen, relative angle and the unknown one.
type Shot = (i32, [i32; 10]);

/// Each step's shots and how long until the next one.
fn step(number: i32) -> (&'static [Shot], u64) {
    match number {
        1 => (
            &[
                (CAMERA_1, [400, 75, -25, 0, 2500, 0, 0, 1, 0, 0]),
                (CAMERA_1, [400, 75, -25, 0, 2500, 0, 0, 1, 0, 0]),
            ],
            300,
        ),
        2 => (
            &[(CAMERA_1, [1800, -45, -45, 5000, 5000, 0, 0, 1, 0, 0])],
            4900,
        ),
        3 => (
            &[(CAMERA_1, [2500, -120, -45, 5000, 5000, 0, 0, 1, 0, 0])],
            4900,
        ),
        4 => (
            &[(CAMERA_2, [2200, 130, 0, 0, 1500, -20, 15, 1, 0, 0])],
            1400,
        ),
        5 => (
            &[(CAMERA_2, [2300, 100, 0, 2000, 4500, 0, 10, 1, 0, 0])],
            2500,
        ),
        6 => (&[], 1700),
        7 => (
            &[
                (CAMERA_4, [1500, 210, 0, 0, 1500, 0, 0, 1, 0, 0]),
                (CAMERA_4, [900, 255, 0, 5000, 6500, 0, 10, 1, 0, 0]),
            ],
            6000,
        ),
        8 => (&[(CAMERA_4, [900, 255, 0, 0, 1500, 0, 10, 1, 0, 0])], 1000),
        9 => (
            &[(CAMERA_4, [1000, 255, 0, 7000, 17_000, 0, 25, 1, 0, 0])],
            3000,
        ),
        10 => (&[], 200),
        11 => (&[], 6800),
        12 => (&[(BELETH, [0, 270, -5, 0, 4000, 0, 0, 1, 0, 0])], 3500),
        13 => (&[(BELETH, [800, 270, 10, 3000, 6000, 0, 0, 1, 0, 0])], 5000),
        14 => (
            &[
                (CAMERA_3, [100, 270, 15, 0, 5000, 0, 0, 1, 0, 0]),
                (CAMERA_3, [100, 270, 15, 0, 5000, 0, 0, 1, 0, 0]),
            ],
            100,
        ),
        15 => (
            &[(CAMERA_3, [100, 270, 15, 3000, 6000, 0, 5, 1, 0, 0])],
            1400,
        ),
        16 => (&[], 200),
        17 => (&[], 2000),
        18 => (
            &[(CAMERA_3, [700, 270, 20, 1500, 8000, 0, 0, 1, 0, 0])],
            6900,
        ),
        19 => (&[(CAMERA_3, [40, 260, 0, 0, 4000, 0, 0, 1, 0, 0])], 3000),
        20 => (&[(CAMERA_3, [40, 280, 0, 0, 4000, 5, 0, 1, 0, 0])], 3000),
        21 => (&[(CAMERA_3, [5, 250, 5, 0, 13_000, 20, 15, 1, 0, 0])], 1000),
        22 => (&[], 4000),
        23 => (&[], 6800),
        26 => (
            &[
                (CAMERA_3, [400, 290, 25, 0, 10_000, 0, 0, 1, 0, 0]),
                (CAMERA_3, [400, 290, 25, 0, 10_000, 0, 0, 1, 0, 0]),
                (CAMERA_3, [400, 110, 25, 4000, 10_000, 0, 0, 1, 0, 0]),
            ],
            4000,
        ),
        27 => (
            &[(CAMERA_3, [400, 295, 25, 4000, 5000, 0, 0, 1, 0, 0])],
            4500,
        ),
        28 => (
            &[(CAMERA_3, [400, 295, 10, 4000, 11_000, 0, 25, 1, 0, 0])],
            9000,
        ),
        29 => (
            &[
                (CAMERA_3, [250, 90, 25, 0, 1000, 0, 0, 1, 0, 0]),
                (CAMERA_3, [250, 90, 25, 0, 10_000, 0, 0, 1, 0, 0]),
            ],
            2000,
        ),
        30 => (&[], 3500),
        31 => (
            &[
                (CAMERA_2, [800, 180, 0, 0, 4000, 0, 10, 1, 0, 0]),
                (CAMERA_2, [800, 180, 0, 0, 4000, 0, 10, 1, 0, 0]),
            ],
            0,
        ),
        _ => (&[], 0),
    }
}

fn inside(world: &World) -> Vec<i32> {
    let mut players = players_in_zone(world, BELETH_CHAMBER);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

fn broadcast(world: &World, pkt: &[u8]) {
    for player in inside(world) {
        send_to_player(world, player, pkt.to_vec());
    }
}

/// The one standing in the chamber, dead or alive.
fn there(world: &World, npc_id: i32) -> Option<i32> {
    let all = world.npcs_with_id(npc_id);
    all.iter().copied().find(|&n| instance_of(world, n) == 0)
}

fn remove(world: &mut World, npc_ids: &[i32]) {
    for &npc_id in npc_ids {
        for npc in world.npcs_with_id(npc_id).to_vec() {
            if instance_of(world, npc) == 0 {
                crate::game_loop::npc::delete_me(world, npc);
            }
        }
    }
}

/// `deleteAll()`: the corpses go in their own time.
fn remove_likenesses(world: &mut World) {
    world.beleth.right = 0;
    for npc in crate::game_loop::npc::bosses::common::living_npcs(world, LIKENESS) {
        crate::game_loop::npc::delete_me(world, npc);
    }
}

/// Everyone in the chamber only watches from now on.
fn hold(ctx: &mut QuestCtx) {
    for player in inside(ctx.world) {
        ctx.retarget(player);
        let servitor = ctx.owner_servitor();
        for oid in [Some(player), servitor].into_iter().flatten() {
            if ctx.world.beleth.held.iter().any(|h| h.0 == oid) {
                continue;
            }
            let flags = ctx.world.objects.get_component::<AdminFlags>(&oid);
            let before = flags.is_some_and(|f| f.invul);
            ctx.world.beleth.held.push((oid, before));
            ctx.npc_stop_move(oid);
            spellbind(ctx.world, oid);
        }
    }
}

fn spellbind(world: &mut World, oid: i32) {
    update_admin_flags(world, oid, |f| f.invul = true);
    world
        .objects
        .add_components(&oid, (SkillsDisabled, Immobilized));
}

/// The scene is over, also for those who are no longer there.
fn release(world: &mut World) {
    for (oid, before) in std::mem::take(&mut world.beleth.held) {
        if !world.objects.has_component::<Immobilized>(&oid) {
            continue;
        }
        update_admin_flags(world, oid, |f| f.invul = before);
        world.objects.remove_component::<SkillsDisabled>(&oid);
        world.objects.remove_component::<Immobilized>(&oid);
    }
}

/// One who is only seen: neither struck nor striking.
fn show(
    ctx: &mut QuestCtx,
    npc_id: i32,
    (x, y, z, heading): (i32, i32, i32, i32),
    summoned: bool,
) -> Option<i32> {
    let npc = crate::game_loop::npc::spawn_npc_at(ctx.world, npc_id, x, y, z, heading)?;
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc)
    {
        n.show_summon_animation = summoned;
    }
    crate::game_loop::npc::introduce_npc(ctx.world, npc);
    if npc_id != PRIESTESS {
        ctx.npc_disable_core_ai(npc);
        spellbind(ctx.world, npc);
    }
    Some(npc)
}

fn show_skill(world: &World, skill: i32) {
    let Some(beleth) = there(world, BELETH) else {
        return;
    };
    if let Some((x, y, z)) = pos_of(world, beleth) {
        let own = (beleth, x, y, z);
        broadcast(
            world,
            &sp::magic_skill_use_raw(own, own, skill, 1, 2000, 0, None),
        );
    }
}

fn gesture(world: &World, action: i32) {
    if let Some(beleth) = there(world, BELETH) {
        broadcast(world, &sp::social_action(beleth, action));
    }
}

fn music(world: &World, camera: i32, track: &str) {
    if let Some(eye) = there(world, camera)
        && let Some((x, y, z)) = pos_of(world, eye)
    {
        broadcast(world, &sp::play_sound_at(track, eye, x, y, z));
    }
}

/// On a circle around (`SHOWN_AT.0`, `y`), as Java cuts it to whole units.
fn on_circle(radius: f64, angle: f64, y: i32) -> (i32, i32) {
    (
        (radius * angle.cos() + f64::from(SHOWN_AT.0)) as i32,
        (radius * angle.sin() + f64::from(y)) as i32,
    )
}

fn play(ctx: &mut QuestCtx, number: i32) {
    ctx.world.beleth.scene = number;
    let place = |npc_id, x, y, z| (npc_id, (x, y, z, 0));
    match number {
        1 => {
            grand_boss::set_status(ctx.world, BELETH, FIGHTING);
            hold(ctx);
            for (camera, at) in [
                place(CAMERA_1, 16_323, 213_142, -9357),
                place(CAMERA_2, 16_323, 210_741, -9357),
                place(CAMERA_3, 16_323, 213_170, -9357),
                place(CAMERA_4, 16_323, 214_917, -9356),
            ] {
                ctx.add_spawn(camera, at, false, 0, 0);
            }
            music(ctx.world, CAMERA_1, "BS07_A");
        }
        6 => set_door_by_id(ctx.world, ENTRY_DOOR, false),
        8 => {
            ctx.add_spawn(WHIRLPOOL, (16_323, 214_917, -9356, 0), false, 0, 0);
        }
        10 => {
            show(ctx, BELETH, (16_321, 214_211, -9352, 49_369), false);
        }
        11 => gesture(ctx.world, 1),
        16 => {
            if let Some(beleth) = there(ctx.world, BELETH) {
                let (x, y, z, heading) = SHOWN_AT;
                ctx.npc_teleport(beleth, (x, y, z));
                ctx.npc_set_heading(beleth, heading);
            }
        }
        17 => show_skill(ctx.world, SUMMONING),
        19 => {
            for i in 0..6 {
                let (x, y) = on_circle(150.0, f64::from(i) * 1.046_666_667, SHOWN_AT.1);
                show(ctx, LIKENESS, (x, y, SHOWN_AT.2, SHOWN_AT.3), true);
            }
        }
        22 => gesture(ctx.world, 3),
        23 => show_skill(ctx.world, SELF_DESTRUCTION),
        CURTAIN => {
            remove(
                ctx.world,
                &[BELETH, LIKENESS, CAMERA_1, CAMERA_2, CAMERA_3, CAMERA_4],
            );
            release(ctx.world);
            ctx.world.beleth.scene = 0;
            ctx.world.beleth.struck = ctx.world.tick;
            ctx.add_timer(WATCH, WATCH_MS, 0, 0);
            ctx.add_timer(WAVE, WAVE_MS, 0, 0);
            return;
        }
        FALL => {
            if let Some(beleth) = there(ctx.world, BELETH) {
                ctx.npc_do_die(beleth, 0);
            }
            // `new Location(16323, 213170, -9357)`: heading 0, not the centre's.
            ctx.add_spawn(CAMERA_3, (CENTER.0, CENTER.1, CENTER.2, 0), false, 0, 0);
            music(ctx.world, CAMERA_3, "BS07_D");
        }
        30 => {
            show(ctx, PRIESTESS, CENTER, true);
            remove(ctx.world, &[BELETH]);
            ctx.add_spawn(CAMERA_2, (14_056, 213_170, -9357, 0), false, 0, 0);
        }
        _ => {}
    }
    let (shots, next) = step(number);
    for &(eye, [force, a1, a2, time, lasts, turn, rise, wide, angle, unk]) in shots {
        if let Some(eye) = there(ctx.world, eye) {
            let pkt = sp::special_camera(
                eye, force, a1, a2, time, 0, lasts, turn, rise, wide, angle, unk,
            );
            broadcast(ctx.world, &pkt);
        }
    }
    if number == FALL {
        gesture(ctx.world, 5);
    }
    if number < END {
        ctx.add_timer(SCENE, next, 0, 0);
        return;
    }
    for door in INNER_DOORS {
        set_door_by_id(ctx.world, door, true);
    }
    remove(ctx.world, &FIGHT);
    release(ctx.world);
    ctx.world.beleth.scene = 0;
}

/// Sixteen around the middle, every second of them rooted; then the corners of
/// a square, the middles of its sides, rooted too, and the points between.
fn wave(ctx: &mut QuestCtx) {
    let mut places = Vec::with_capacity(32);
    for i in 0..16 {
        let at = on_circle(650.0, f64::from(i) * 0.39, CENTER.1);
        places.push((at, i % 2 == 1));
    }
    let middle = |a: (i32, i32), b: (i32, i32)| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
    let corner = |i: i32| on_circle(1700.0, f64::from(i % 4) * 1.57 + 0.78, CENTER.1);
    for i in 0..4 {
        let (a, b) = (corner(i), corner(i + 1));
        let half = middle(a, b);
        places.push((a, true));
        places.push((half, true));
        places.push((middle(a, half), false));
        places.push((middle(half, b), false));
    }
    let mut there = Vec::with_capacity(places.len());
    for ((x, y), rooted) in places {
        let at = (x, y, CENTER.2, CENTER.3);
        if let Some(npc) = ctx.add_spawn(LIKENESS, at, false, 0, 0) {
            if rooted {
                ctx.npc_set_immobilized(npc, true);
            }
            there.push(npc);
        }
    }
    if !there.is_empty() {
        let right = there[ctx.roll(there.len() as i32) as usize];
        ctx.world.beleth.right = right;
    }
}

/// Nobody has struck for too long: the chamber is as it was before.
fn call_off(ctx: &mut QuestCtx) {
    for timer in [SCENE, WAVE, WATCH] {
        ctx.cancel_timer(timer, 0, 0);
    }
    release(ctx.world);
    remove(ctx.world, &FIGHT);
    for player in inside(ctx.world) {
        let pick = ctx.world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(ctx.world, player, pick);
    }
    reset(ctx.world);
}

/// He may be challenged: also at the server's start, and on his return.
pub(crate) fn reset(world: &mut World) {
    world.beleth = Chamber {
        heir: world.beleth.heir,
        ..Default::default()
    };
    if grand_boss::status(world, BELETH) != Some(grand_boss::ALIVE) {
        grand_boss::set_status(world, BELETH, grand_boss::ALIVE);
    }
    set_door_by_id(world, ENTRY_DOOR, true);
}

/// The ring's heir, in the chamber and in the global variables.
fn set_heir(world: &mut World, heir: i32) {
    world.beleth.heir = heir;
    if heir == 0 {
        crate::game_loop::upkeep::global_vars::remove(world, HEIR_VAR);
    } else {
        crate::game_loop::upkeep::global_vars::set(world, HEIR_VAR, heir);
    }
}

/// At the server's start: a ring nobody took is in its coffin again, for the
/// same heir. Java forgets both (F270).
pub(crate) fn restore_coffin(world: &mut World) {
    let heir = crate::game_loop::upkeep::global_vars::get_i64(world, HEIR_VAR, 0) as i32;
    if heir == 0 {
        return;
    }
    world.beleth.heir = heir;
    if there(world, STONE_COFFIN).is_none() {
        let (x, y, z, heading) = COFFIN_PLACE;
        crate::game_loop::npc::spawn_npc_at(world, STONE_COFFIN, x, y, z, heading);
    }
}

fn fighting(ctx: &QuestCtx) -> bool {
    ctx.world.beleth.scene == 0 && ctx.npc_instance() == 0
}

/// Begins a cast unless he is busy with one; he stands still for it.
fn cast(ctx: &mut QuestCtx, npc: i32, target: i32, skill: (i32, i32)) {
    if ctx.is_oid_dead(npc)
        || ctx.is_oid_dead(target)
        || ctx.world.objects.has_component::<Casting>(&npc)
    {
        return;
    }
    ctx.npc_stop_move(npc);
    ctx.npc_do_cast(npc, target, skill);
}

/// The first living player within reach.
fn near(ctx: &QuestCtx, npc: i32, range: i32) -> Option<i32> {
    let mut players = ctx.visible_players(npc, range);
    players.retain(|&p| !is_dead(ctx.world, p));
    players.first().copied()
}

/// What follows a cast of his.
fn go_on(ctx: &mut QuestCtx) {
    let (npc, player) = (ctx.npc, ctx.player);
    if ctx.world.objects.has_component::<Casting>(&npc) {
        return;
    }
    if player != 0 && !is_dead(ctx.world, player) {
        if within_2d(ctx.world, npc, player, 890.0) {
            cast(ctx, npc, player, FIREBALL);
        } else if !crate::game_loop::abnormal::is_movement_disabled(ctx.world, npc)
            && let (Some(from), Some(to)) = (pos_of(ctx.world, npc), pos_of(ctx.world, player))
        {
            let away = crate::geo::distance::distance_2d_xy(from.0, from.1, to.0, to.1) - 890.0;
            ctx.npc_start_follow(npc, player);
            // `npc.isRunning() ? getRunSpeed() : getWalkSpeed()`: the live
            // speed, buffs and debuffs included, read after the follow starts.
            let speed = ctx
                .world
                .objects
                .get_component::<crate::model::components::stats::Speeds>(&npc)
                .map_or(160.0, |s| s.move_speed())
                .max(1.0);
            let ms = (away.max(0.0) / speed * 1000.0) as u64;
            ctx.add_timer(CHASED, ms.max(100), npc, player);
        }
        return;
    }
    if ctx.roll(100) < 40
        && let Some(player) = near(ctx, npc, 200)
    {
        cast(ctx, npc, player, LIGHTNING);
    } else if let Some(player) = near(ctx, npc, 950) {
        cast(ctx, npc, player, FIREBALL);
    } else {
        ctx.npc_clear_aggro(npc);
    }
}

/// `skill.hasEffectType(EffectType.HEAL)`.
fn heals(world: &World, skill: i32, level: i32) -> bool {
    let data = world.data.skill_data.get(skill, level);
    data.is_some_and(|s| {
        s.effects.iter().any(|e| {
            matches!(
                e,
                SkillEffect::Heal { .. }
                    | SkillEffect::HealPercent { .. }
                    | SkillEffect::HpCpHeal { .. }
            )
        })
    })
}

pub struct Beleth;

impl QuestScript for Beleth {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Beleth"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Beleth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[STONE_COFFIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[STONE_COFFIN]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[PRIESTESS]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BELETH, LIKENESS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BELETH, LIKENESS]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BELETH, LIKENESS]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[BELETH, LIKENESS]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[BELETH]
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &[BELETH, LIKENESS]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[BELETH_CHAMBER]
    }

    /// The priestess has no page of her own.
    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// The coffin's lid.
    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id != STONE_COFFIN {
            return None;
        }
        let page = if ctx.world.beleth.heir == ctx.player {
            set_heir(ctx.world, 0);
            ctx.give_items(RING, 1);
            "32470a.htm"
        } else {
            "32470b.htm"
        };
        let path = format!("{}data/html/default/{page}", ctx.world.data.root);
        read_htm_for(ctx.world, ctx.player, path)
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone: i32) {
        if !ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&creature)
            || instance_of(ctx.world, creature) != 0
            || grand_boss::status(ctx.world, BELETH) != Some(grand_boss::ALIVE)
        {
            return;
        }
        remove(ctx.world, &[PRIESTESS, STONE_COFFIN]);
        set_heir(ctx.world, 0);
        grand_boss::set_status(ctx.world, BELETH, WAITING);
        let minutes = ctx.world.cfg.grand_boss.beleth_wait_minutes.max(0) as u64;
        ctx.add_timer(SCENE, (minutes * 60_000).max(100), 0, 0);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        if !fighting(ctx) {
            return;
        }
        let npc = ctx.npc;
        ctx.npc_set_running(npc);
        if ctx.roll(100) < 60 && near(ctx, npc, 300).is_some() {
            cast(ctx, npc, npc, BLEED);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            SCENE => {
                let next = ctx.world.beleth.scene + 1;
                play(ctx, next);
            }
            WAVE if ctx.world.beleth.killed < LIKENESSES_TO_KILL => wave(ctx),
            WAVE => {
                ctx.add_spawn(BELETH, CENTER, false, 0, 0);
            }
            FELLED => {
                remove(ctx.world, &[BELETH]);
                show(ctx, BELETH, CENTER, false);
                ctx.add_spawn(STONE_COFFIN, COFFIN_PLACE, false, 0, 0);
                ctx.add_timer(SCENE, 900, 0, 0);
            }
            WATCH => {
                if ctx.world.tick >= ctx.world.beleth.struck + UNSTRUCK_TICKS {
                    call_off(ctx);
                } else {
                    ctx.add_timer(WATCH, WATCH_MS, 0, 0);
                }
            }
            AFTER_CAST if fighting(ctx) && !ctx.is_oid_dead(npc) => go_on(ctx),
            CHASED if fighting(ctx) && !ctx.is_oid_dead(npc) => {
                let player = ctx.player;
                ctx.npc_set_active(npc);
                cast(ctx, npc, player, FIREBALL);
            }
            _ => {}
        }
    }

    /// He still holds the cast that has just ended, so what follows waits.
    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        if fighting(ctx) {
            let (npc, player) = (ctx.npc, ctx.player);
            ctx.add_timer(AFTER_CAST, 100, npc, player);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, skill_level: i32, _targets: &[i32]) {
        if fighting(ctx) && heals(ctx.world, skill_id, skill_level) && ctx.roll(100) < 80 {
            let (npc, player) = (ctx.npc, ctx.player);
            cast(ctx, npc, player, HORN_OF_RISING);
        }
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if fighting(ctx) && ctx.roll(100) < 40 && near(ctx, npc, 200).is_some() {
            cast(ctx, npc, player, FIREBALL);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !fighting(ctx) {
            return;
        }
        ctx.world.beleth.struck = ctx.world.tick;
        let (npc, attacker) = (ctx.npc, ctx.player);
        if ctx.roll(100) < 40 {
            return;
        }
        if !within_2d(ctx.world, npc, attacker, 500.0) || ctx.roll(100) < 80 {
            let mut all = crate::game_loop::npc::bosses::common::living_npcs(ctx.world, LIKENESS);
            all.extend(crate::game_loop::npc::bosses::common::living_npcs(
                ctx.world, BELETH,
            ));
            for one in all {
                if within_2d(ctx.world, one, attacker, 900.0) {
                    cast(ctx, one, attacker, FIREBALL);
                }
            }
        } else if let Some(player) = near(ctx, npc, 200) {
            cast(ctx, npc, player, LIGHTNING);
        } else if !ctx.world.objects.has_component::<Casting>(&npc) {
            ctx.npc_clear_aggro(npc);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !fighting(ctx) {
            return;
        }
        if ctx.npc_id == LIKENESS {
            if ctx.npc != ctx.world.beleth.right {
                return;
            }
            remove_likenesses(ctx.world);
            ctx.world.beleth.killed += 1;
            ctx.add_timer(WAVE, WAVE_MS, 0, 0);
            return;
        }
        ctx.cancel_timer(WATCH, 0, 0);
        let heir = ctx.group_leader().unwrap_or(ctx.player);
        set_heir(ctx.world, heir);
        ctx.world.beleth.killed = 0;
        remove_likenesses(ctx.world);
        // His body lies in the middle of the hall, for all to see.
        ctx.world.beleth.scene = FALL - 1;
        hold(ctx);
        ctx.add_timer(FELLED, 100, 0, 0);
    }
}

pub struct Wormhole;

impl QuestScript for Wormhole {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Wormhole"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Beleth/Wormhole"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WORMHOLE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WORMHOLE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[WORMHOLE]
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(with_limits(ctx, "33901-1.html"))
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleport" || ctx.npc_id != WORMHOLE {
            return None;
        }
        match grand_boss::status(ctx.world, BELETH)? {
            grand_boss::ALIVE => {}
            WAITING | FIGHTING => return Some("33901-4.html".to_string()),
            _ => return Some("33901-5.html".to_string()),
        }
        if !ctx.is_in_party() {
            return Some(with_limits(ctx, "33901-2.html"));
        }
        if !ctx.leads_group() {
            return Some("33901-3.html".to_string());
        }
        let members = ctx.players_for_each(true, true);
        let cfg = &ctx.world.cfg.grand_boss;
        let count = members.len() as i32;
        if count < cfg.beleth_min_players {
            return Some(with_limits(ctx, "33901-2.html"));
        }
        if count > cfg.beleth_max_players {
            // The page that names both limits.
            return Some(with_limits(ctx, "33901-1.html"));
        }
        let (x, y, z) = ENTRANCE;
        for member in members {
            if ctx.in_range_of_npc(member, 1000, true) {
                ctx.retarget(member);
                ctx.teleport_scattered(x, y, z);
            }
        }
        None
    }
}

fn with_limits(ctx: &QuestCtx, page: &str) -> String {
    let cfg = &ctx.world.cfg.grand_boss;
    ctx.get_htm(page)
        .replace("%min%", &cfg.beleth_min_players.to_string())
        .replace("%max%", &cfg.beleth_max_players.to_string())
}
