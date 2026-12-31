//! The fight: Scarlet's morphs, the finish cinematic, the fight loop, the
//! songs and the demon and portrait spawns.

use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, skills};
use commons::number::ToNumber;
use data::model::npc::Npc;

use super::scarlet_ai::arm_scarlet_ai;
use super::{
    DEMON_IDS, FIRST_MORPH_SKILL, FIRST_ROOM_DOORS, FIRST_ROUTE_DOORS, MORPH_CAMERA,
    MOURNFUL_CHORALE_PRELUDE, PORTRAIT_IDS, PORTRAIT_SPAWNS, PRELUDE_SKILL, SCARLET_POS, SCARLET1,
    SCARLET2, SECOND_ROOM_DOORS, SECOND_ROUTE_DOORS, SECOND_SCARLET_WEAPON, STEP_FIRST_MORPH,
    STEP_SECOND_MORPH, alive_in_instance, camera, instance_members, open_doors, set_frozen,
    set_players_frozen, social, spawn_frozen, var_oid,
};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::components::space::Position;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

/// Java `onAttack(SCARLET1)`: cross the 80 % / 20 % HP thresholds once each,
/// arming the morphs. `scarlet_oid` is the struck Scarlet.
pub(crate) fn on_scarlet_attack(world: &mut World, scarlet_oid: i32, npc_id: i32) {
    let instance_id = helpers::instance_of(world, scarlet_oid);
    if instance_id == 0 {
        return;
    }
    // Both forms wake their skill AI on the first blow (Java `onAttack` arms the
    // ATTACK/RANDOM_TARGET timers).
    arm_scarlet_ai(world, instance_id);

    if npc_id != SCARLET1 {
        return; // only the first form morphs
    }
    let Some((cur, max)) = helpers::hp_pair(world, scarlet_oid) else {
        return;
    };
    let mut sv = world
        .objects
        .get_component::<data::model::npc::Npc>(&scarlet_oid)
        .map_or(0, |n| n.script_value);

    // Two checks, not one: a blow that takes her from above 80 % to below
    // 20 % arms both morphs, as Java's two separate `if`s do.
    if sv == 0 && cur < max * 0.80 {
        sv = 1;
        set_script_value(world, scarlet_oid, sv);
        schedule_fight(world, instance_id, STEP_FIRST_MORPH, 1000);
    }
    if sv == 1 && cur < max * 0.20 {
        set_script_value(world, scarlet_oid, 2);
        schedule_fight(world, instance_id, STEP_SECOND_MORPH, 1000);
    }
}

/// Java `onKill(SCARLET2)`: the final form falls — cut Frintezza's song and roll
/// the finish cinematic (its death, then the doors reopen).
pub(crate) fn on_scarlet_killed(world: &mut World, killer_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    // The song loops stop the moment the fight is won.
    world.instances.set_var(instance_id, "fightActive", 0);
    world
        .instances
        .set_var(instance_id, "finisher", i64::from(killer_oid));
    let frintezza = var_oid(world, instance_id, "frintezza");
    if frintezza != 0 {
        instances::broadcast_to_instance(
            world,
            instance_id,
            &server_packets::magic_skill_canceld(frintezza),
        );
    }
    schedule_finish(world, instance_id, 0, 500);
    // `killPortraitsAndDemons`, then `finishInstance()`: the instance closes
    // after the configured minutes.
    for oid in alive_in_instance(world, instance_id, &DEMON_IDS)
        .into_iter()
        .chain(alive_in_instance(world, instance_id, &PORTRAIT_IDS))
    {
        crate::game_loop::npc::death::npc_do_die(world, oid, 0);
    }
    for i in 0..PORTRAIT_SPAWNS.len() {
        world
            .instances
            .set_var(instance_id, &format!("portrait{i}"), 0);
    }
    world.instances.set_var(instance_id, "demonCount", 0);
    let minutes = world.cfg.general.instance_finish_time_min;
    instances::finish_instance(world, instance_id, minutes);
}

/// `setRHandId` / `setLHandId`, and her `NpcInfo` again so it shows.
pub(super) fn hold_weapon(world: &mut World, oid: i32, item_id: i32, left_hand: bool) {
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&oid)
    {
        if left_hand {
            n.lhand_override = Some(item_id);
        } else {
            n.rhand_override = Some(item_id);
        }
    }
    crate::game_loop::npc::introduce_npc(world, oid);
}

fn schedule_finish(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    let task = ScheduledTask::FrintezzaFinish { instance_id, step };
    world.schedule_in(ms_to_ticks(delay_ms).max(1), task);
}

/// The finish cinematic, Java's `FINISH_CAMERA_1` .. `_5`: two shots of the
/// fallen Scarlet; 7.4 s later Frintezza dies by the hand that felled her,
/// and from 7.5 s three more shots of him; the doors reopen 16 s after that.
pub(crate) fn handle_finish_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading").to_i32();
    match step {
        0 => {
            let scarlet = var_oid(world, instance_id, "activeScarlet");
            if scarlet != 0 {
                camera(
                    world,
                    instance_id,
                    scarlet,
                    300,
                    heading - 180,
                    5,
                    0,
                    7000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
                camera(
                    world,
                    instance_id,
                    scarlet,
                    200,
                    heading,
                    85,
                    4000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 1, 7400);
            schedule_finish(world, instance_id, 2, 7500);
        }
        // `frintezza.doDie(player)`; his invulnerability does not stop it.
        1 => {
            if frintezza != 0 {
                set_frozen(world, frintezza, false, false);
                let finisher = var_oid(world, instance_id, "finisher");
                crate::game_loop::npc::death::npc_do_die(world, frintezza, finisher);
            }
        }
        2 => {
            if frintezza != 0 {
                camera(
                    world,
                    instance_id,
                    frintezza,
                    100,
                    120,
                    5,
                    0,
                    7000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
                camera(
                    world,
                    instance_id,
                    frintezza,
                    100,
                    90,
                    5,
                    5000,
                    15000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 3, 7000);
        }
        3 => {
            if frintezza != 0 {
                camera(
                    world,
                    instance_id,
                    frintezza,
                    900,
                    90,
                    25,
                    7000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_finish(world, instance_id, 4, 9000);
        }
        // Every door opens again and control returns for the way out.
        4 => {
            for group in [
                FIRST_ROOM_DOORS,
                FIRST_ROUTE_DOORS,
                SECOND_ROOM_DOORS,
                SECOND_ROUTE_DOORS,
            ] {
                open_doors(world, instance_id, group);
            }
            set_players_frozen(world, instance_id, false);
            world.instances.set_var(instance_id, "cleared", 1);
        }
        _ => {}
    }
}

fn handle_fight_step_inner(world: &mut World, instance_id: i32, step: u8) {
    let scarlet = var_oid(world, instance_id, "activeScarlet");
    let frintezza = var_oid(world, instance_id, "frintezza");
    let heading = world.instances.get_var(instance_id, "newHeading").to_i32();
    match step {
        // SCARLET_FIRST_MORPH: she casts 5017, and Frintezza plays.
        STEP_FIRST_MORPH => {
            if scarlet != 0 {
                crate::game_loop::npc::cast::cast_skill(
                    world,
                    scarlet,
                    scarlet,
                    FIRST_MORPH_SKILL,
                    1,
                );
            }
            play_song(world, instance_id);
        }
        // SCARLET_SECOND_MORPH: the party, the demons and Scarlet freeze; the
        // song is cut and its 90 s timer starts over.
        STEP_SECOND_MORPH => {
            set_players_frozen(world, instance_id, true);
            set_demons_frozen(world, instance_id, true);
            if scarlet != 0 {
                crate::game_loop::combat::abort_attack(world, scarlet);
                crate::game_loop::skills::cast::abort_cast(world, scarlet);
                set_frozen(world, scarlet, true, true);
            }
            if frintezza != 0 {
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_canceld(frintezza),
                );
            }
            schedule_song(world, instance_id);
            schedule_fight(world, instance_id, MORPH_CAMERA + 1, 2000);
        }
        // `_CAMERA_1`: Frintezza gestures; the shot snaps in, then holds.
        s if s == MORPH_CAMERA + 1 => {
            social(world, instance_id, frintezza, 4);
            camera(
                world,
                instance_id,
                frintezza,
                250,
                120,
                15,
                0,
                1000,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                frintezza,
                250,
                120,
                15,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 2, 7000);
        }
        // `_CAMERA_2`: the Mournful Chorale Prelude again.
        s if s == MORPH_CAMERA + 2 => {
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::ex_show_screen_message_npc_string(
                    MOURNFUL_CHORALE_PRELUDE,
                    2,
                    5000,
                    &[],
                ),
            );
            camera(
                world,
                instance_id,
                frintezza,
                500,
                70,
                15,
                3000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            if let Some(p) = maybe_position(world, frintezza) {
                let src = (frintezza, p.x, p.y, p.z);
                instances::broadcast_to_instance(
                    world,
                    instance_id,
                    &server_packets::magic_skill_use_raw(
                        src,
                        src,
                        PRELUDE_SKILL,
                        1,
                        34000,
                        0,
                        None,
                    ),
                );
            }
            schedule_fight(world, instance_id, MORPH_CAMERA + 3, 3000);
        }
        s if s == MORPH_CAMERA + 3 => {
            camera(
                world,
                instance_id,
                frintezza,
                2500,
                90,
                12,
                6000,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 4, 3000);
        }
        // `_CAMERA_4`: the shot turns to face Scarlet; where she stands is
        // kept for her final form.
        s if s == MORPH_CAMERA + 4 => {
            let (x, y, z, scarlet_heading) = world
                .objects
                .get_component::<Position>(&scarlet)
                .map_or(SCARLET_POS, |p| (p.x, p.y, p.z, p.heading));
            let heading = facing_heading(scarlet_heading);
            for (key, value) in [
                ("scarletX", x),
                ("scarletY", y),
                ("scarletZ", z),
                ("scarletH", scarlet_heading),
                ("newHeading", heading),
            ] {
                world.instances.set_var(instance_id, key, i64::from(value));
            }
            camera(
                world,
                instance_id,
                scarlet,
                250,
                heading,
                12,
                0,
                1000,
                0,
                0,
                1,
                0,
                0,
            );
            camera(
                world,
                instance_id,
                scarlet,
                250,
                heading,
                12,
                0,
                10000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 5, 500);
        }
        // `_CAMERA_5`: the first form dies by her own hand.
        s if s == MORPH_CAMERA + 5 => {
            if scarlet != 0 {
                crate::game_loop::npc::death::npc_do_die(world, scarlet, scarlet);
            }
            camera(
                world,
                instance_id,
                scarlet,
                450,
                heading,
                14,
                8000,
                8000,
                0,
                0,
                1,
                0,
                0,
            );
            schedule_fight(world, instance_id, MORPH_CAMERA + 6, 6250);
            schedule_fight(world, instance_id, MORPH_CAMERA + 7, 7200);
        }
        s if s == MORPH_CAMERA + 6 => {
            if scarlet != 0 {
                crate::game_loop::npc::death::despawn_npc_by_oid(world, scarlet);
            }
        }
        // `_CAMERA_7`: the final form rises where the first one fell.
        s if s == MORPH_CAMERA + 7 => {
            let at = |key: &str| world.instances.get_var(instance_id, key).to_i32();
            let (x, y, z, scarlet_heading) = (
                at("scarletX"),
                at("scarletY"),
                at("scarletZ"),
                at("scarletH"),
            );
            if let Some(scarlet2) =
                spawn_frozen(world, instance_id, SCARLET2, x, y, z, scarlet_heading, true)
            {
                world
                    .instances
                    .set_var(instance_id, "activeScarlet", i64::from(scarlet2));
                hold_weapon(world, scarlet2, SECOND_SCARLET_WEAPON, true);
                camera(
                    world,
                    instance_id,
                    scarlet2,
                    450,
                    heading,
                    12,
                    500,
                    14000,
                    0,
                    0,
                    1,
                    0,
                    0,
                );
            }
            schedule_fight(world, instance_id, MORPH_CAMERA + 8, 8100);
        }
        s if s == MORPH_CAMERA + 8 => {
            social(world, instance_id, scarlet, 2);
            schedule_fight(world, instance_id, MORPH_CAMERA + 9, 9000);
        }
        // `_CAMERA_9`: she wakes, the party and the demons with her, and
        // Frintezza plays.
        s if s == MORPH_CAMERA + 9 => {
            if scarlet != 0 {
                set_frozen(world, scarlet, false, false);
            }
            set_players_frozen(world, instance_id, false);
            set_demons_frozen(world, instance_id, false);
            play_song(world, instance_id);
        }
        _ => {}
    }
}

/// `_CAMERA_4`'s turn: the reverse of Scarlet's heading, in degrees.
fn facing_heading(heading: i32) -> i32 {
    let degrees = (f64::from(heading) / 182.044_444_444).to_i32();
    if heading < 32768 {
        (180 - degrees).abs()
    } else {
        (540 - degrees).abs()
    }
}

/// `deactivateDemons` / `activateDemons`: rooted and silenced, or free.
fn set_demons_frozen(world: &mut World, instance_id: i32, frozen: bool) {
    for demon in alive_in_instance(world, instance_id, &DEMON_IDS) {
        let invul = world.admin_flags(demon).invul;
        set_frozen(world, demon, frozen, invul);
    }
}

/// Dispatch entry (guards a torn-down instance).
pub(crate) fn handle_fight_step(world: &mut World, instance_id: i32, step: u8) {
    if !world.instances.contains(instance_id) {
        return;
    }
    handle_fight_step_inner(world, instance_id, step);
}

fn schedule_fight(world: &mut World, instance_id: i32, step: u8, delay_ms: u64) {
    let task = ScheduledTask::FrintezzaFight { instance_id, step };
    world.schedule_in(ms_to_ticks(delay_ms).max(1), task);
}

fn set_script_value(world: &mut World, oid: i32, value: i32) {
    world.comp_edit(oid, |n: &mut Npc| n.script_value = value);
}

// ---------------------------------------------------------------------------
// The fight loops (Java `PLAY_RANDOM_SONG`, `SPAWN_DEMONS`, the Dewdrop suicide
// and the demon/portrait `onKill` bookkeeping). Slice 4b.
// ---------------------------------------------------------------------------

const SONG_INTERVAL_MS: u64 = 90_000;
const DEMON_INTERVAL_MS: u64 = 20_000;
/// Java `MAX_DEMONS`.
const MAX_DEMONS: i64 = 24;
const SONG_SKILL: i32 = 5007;
/// The song's matching debuff (Java `skillEffect = SkillHolder(5008, random)`).
const SONG_EFFECT_SKILL: i32 = 5008;
/// The five songs' banners (Java `SKILL_MSG`, by song level 1-5): `NpcStrings`
/// 1000522 Requiem of Hatred, 1000527 Rondo of Solitude, 1000524 Frenetic
/// Toccata, 1000523 Fugue of Jubilation, 1000525 Hypnotic Mazurka.
const SONG_MSGS: [i32; 5] = [1_000_522, 1_000_527, 1_000_524, 1_000_523, 1_000_525];

/// `startQuestTimer("PLAY_RANDOM_SONG", 90 s)`. The tick it is due on is kept
/// so a re-arm (`cancelQuestTimer` + `startQuestTimer` at the second morph)
/// leaves the older one stale.
pub(super) fn schedule_song(world: &mut World, instance_id: i32) {
    let at = world.tick + ms_to_ticks(SONG_INTERVAL_MS);
    world.instances.set_var(instance_id, "songAt", at.to_i64());
    world
        .scheduler
        .schedule(at, ScheduledTask::FrintezzaSong { instance_id });
}

pub(super) fn schedule_demons(world: &mut World, instance_id: i32) {
    let task = ScheduledTask::FrintezzaDemons { instance_id };
    world.schedule_in(ms_to_ticks(DEMON_INTERVAL_MS), task);
}

/// The `PLAY_RANDOM_SONG` **timer**: play a song, then re-arm while the fight
/// lasts.
///
/// Kept separate from [`play_song`] on purpose. Java's `playRandomSong` only
/// performs; the 90 s re-arm lives in the timer case that calls it. The morph
/// steps call it too, and folding the re-arm in here would give every morph its
/// own duplicate song timer.
pub(crate) fn handle_song(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0
        || world.tick.to_i64() < world.instances.get_var(instance_id, "songAt")
    {
        return; // over, or cancelled and re-armed
    }
    play_song(world, instance_id);
    schedule_song(world, instance_id);
}

/// Java `playRandomSong` — Frintezza performs one of five songs: the name on
/// screen, the 5007 animation, and the matching 5008 debuff on every player in
/// the instance.
///
/// Java's `isPlayingSong` guard is not ported because it cannot fire: the flag
/// is set true on entry and false again before the method returns, and nothing
/// else ever sets it, so the check only ever sees `false`.
pub(super) fn play_song(world: &mut World, instance_id: i32) {
    let frintezza = var_oid(world, instance_id, "frintezza");
    let n = world.roll_index(SONG_MSGS.len());
    instances::broadcast_to_instance(
        world,
        instance_id,
        &server_packets::ex_show_screen_message_npc_string_effect(SONG_MSGS[n], 2, 4000, true, &[]),
    );
    if frintezza != 0 {
        if let Some(p) = maybe_position(world, frintezza) {
            // `skill.getSkill().getHitTime()`: the song's own length.
            let hit_time =
                skills::skill_by_id(world, SONG_SKILL, n.to_i32() + 1).map_or(0, |s| s.hit_time);
            let src = (frintezza, p.x, p.y, p.z);
            instances::broadcast_to_instance(
                world,
                instance_id,
                &server_packets::magic_skill_use_raw(
                    src,
                    src,
                    SONG_SKILL,
                    n.to_i32() + 1,
                    hit_time,
                    0,
                    None,
                ),
            );
        }
        // Java `for player: frintezza.setTarget(player); frintezza.doCast(5008)`
        // — the song's matching debuff is meant for everyone (the animation
        // above is the 5007 half). Java's casts come back to back, so the first
        // occupies him and the rest are refused: only one player is ever sung
        // to (J, fixed). Each player gets the effect, with his own land roll
        // (`activateRate` 10 for the two hostile songs), as a cast would.
        let level = n.to_i32() + 1;
        if let Some(skill) = skills::skill_by_id(world, SONG_EFFECT_SKILL, level) {
            for player in instance_members(world, instance_id) {
                skills::effects::apply_skill_effects(world, frintezza, player, &skill);
            }
        }
    }
}

/// `SPAWN_DEMONS`: each still-standing portrait emits one demon (capped at
/// `MAX_DEMONS` alive), then the timer re-arms while any portrait remains.
pub(crate) fn handle_demon_spawn(world: &mut World, instance_id: i32) {
    if world.instances.get_var(instance_id, "fightActive") == 0 {
        return;
    }
    let mut any_portrait = false;
    for (i, s) in PORTRAIT_SPAWNS.iter().enumerate() {
        if var_oid(world, instance_id, &format!("portrait{i}")) == 0 {
            continue; // that portrait is down
        }
        any_portrait = true;
        if world.instances.get_var(instance_id, "demonCount") >= MAX_DEMONS {
            break;
        }
        if instances::spawn_npc(world, instance_id, s[0] + 2, s[5], s[6], s[7], s[8]).is_some() {
            let count = world.instances.get_var(instance_id, "demonCount");
            world
                .instances
                .set_var(instance_id, "demonCount", count + 1);
        }
    }
    if any_portrait {
        schedule_demons(world, instance_id);
    }
}

/// Java `onKill(PORTRAITS)`: a fallen portrait stops emitting demons.
pub(crate) fn on_portrait_killed(world: &mut World, killer_oid: i32, portrait_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    for i in 0..PORTRAIT_SPAWNS.len() {
        if var_oid(world, instance_id, &format!("portrait{i}")) == portrait_oid {
            world
                .instances
                .set_var(instance_id, &format!("portrait{i}"), 0);
        }
    }
}

/// Java `onKill(DEMONS)`: one fewer demon counts against the cap.
pub(crate) fn on_demon_killed(world: &mut World, killer_oid: i32) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    let count = world.instances.get_var(instance_id, "demonCount");
    world
        .instances
        .set_var(instance_id, "demonCount", (count - 1).max(0));
}

// ---------------------------------------------------------------------------
// Scarlet's combat skill AI (Java `ScarletVanHalisha`). A recurring tick, armed
// on the first blow, picks one of the daemon skills by the per-form probability
// table and casts it at a random in-range player. The daemon skills aren't in
// Scarlet's template skill list, so this drives them explicitly (the generic
// NPC AI can't).
// ---------------------------------------------------------------------------
