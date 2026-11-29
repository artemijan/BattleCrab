//! `ai/bosses/Frintezza/LastImperialTomb`: the Frintezza instance (205).
//!
//! Parme (34258) builds the instance. The Hall Alarm's death opens the first
//! room; clearing it, the choir players and the second room opens the route
//! to Frintezza. A minute later the intro plays: the cameras, Frintezza and
//! his four portraits, Scarlet van Halisha rising. Then the fight: a song
//! every 90 s (and at each morph), a demon from every standing portrait
//! every 20 s (up to 24), Scarlet's first morph below 80% HP and her final
//! form below 20%. Her final form's death ends it: the finish scene,
//! Frintezza's death and the doors reopening. The Teleportation Cube (31843)
//! takes members back in to Frintezza's room or out.
//!
//! # Java quirks kept
//!
//! - **The suicidal soldier's self-destruct counts for nothing**:
//!   `onSpellFinished` calls `onKill(npc, null)`, which reads
//!   `killer.getInstanceWorld()` and throws. Only a soldier a player kills
//!   counts toward clearing the first room.
//! - `playRandomSong`'s `isPlayingSong` guard never fires (set and cleared
//!   inside the same call).
//! - The intro spawns its cube at the *first room's* centre, not in
//!   Frintezza's room.
//! - `setRHandId` / `setLHandId` on Scarlet come after her spawn's `NpcInfo`
//!   and nothing re-sends it, so a client sees the new weapon only when it
//!   next receives her info.
//! - The 80% morph is a cast and a song; nothing else changes on her.
//! - `getRandom(1, 5)` picks the song, so all five play.
//! - A re-entering member is moved to Frintezza's room once the instance's
//!   status passes 3 (the route is open); a first entry always lands at the
//!   template's door.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use crate::model::components::combat::{CoreAiDisabled, Immobilized, SkillsDisabled};
use crate::network::server_packets;

const GUIDE: i32 = 34258;
const CUBE: i32 = 31843;
const HALL_ALARM: i32 = 18328;
const HALL_KEEPER_SUICIDAL_SOLDIER: i32 = 18333;
const DARK_CHOIR_PLAYER: i32 = 18339;
const DUMMY: i32 = 29052;
const DUMMY2: i32 = 29053;
const FRINTEZZA: i32 = 29045;
const SCARLET1: i32 = 29046;
const SCARLET2: i32 = 29047;
const MONSTERS_FIRST_ROOM: [i32; 5] = [18329, 18330, 18331, 18332, 18333];
const MONSTERS_SECOND_ROOM: [i32; 5] = [18334, 18335, 18336, 18337, 18338];
const PORTRAITS: [i32; 2] = [29048, 29049];
const DEMONS: [i32; 2] = [29050, 29051];

const FIRST_SCARLET_WEAPON: i32 = 8204;
const SECOND_SCARLET_WEAPON: i32 = 7903;

const FIRST_ROOM_DOORS: [i32; 8] = [
    17130051, 17130052, 17130053, 17130054, 17130055, 17130056, 17130057, 17130058,
];
const SECOND_ROOM_DOORS: [i32; 10] = [
    17130061, 17130062, 17130063, 17130064, 17130065, 17130066, 17130067, 17130068, 17130069,
    17130070,
];
const FIRST_ROUTE_DOORS: [i32; 2] = [17130042, 17130043];
const SECOND_ROUTE_DOORS: [i32; 2] = [17130045, 17130046];

const DEWDROP_OF_DESTRUCTION: i32 = 2276;
const INTRO_SKILL: i32 = 5004;
const FIRST_MORPH_SKILL: i32 = 5017;
const SONG_SKILL: i32 = 5007;
const SONG_EFFECT_SKILL: i32 = 5008;
const PRELUDE_SKILL: i32 = 5006;
/// `SKILL_MSG`: REQUIEM_OF_HATRED, RONDO_OF_SOLITUDE, FRENETIC_TOCCATA,
/// FUGUE_OF_RAPTURE, HYPNOTIC_MAZURKA by song level 1–5.
const SKILL_MSG: [i32; 5] = [1000522, 1000527, 1000524, 1000523, 1000525];
/// `MOURNFUL_CHORALE_PRELUDE`.
const MOURNFUL_CHORALE_PRELUDE: i32 = 1000526;

const ENTER_TELEPORT_FRINTEZZA_ROOM: (i32, i32, i32) = (-87773, -151624, -9168);
const FIRST_ROOM_CENTER: (i32, i32, i32) = (-87904, -141296, -9168);
const SECOND_ROOM_CENTER: (i32, i32, i32) = (-87919, -147013, -9214);

/// `{portrait, x, y, z, heading, demon x, y, z, heading}`.
const PORTRAIT_SPAWNS: [[i32; 9]; 4] = [
    [
        29048, -89381, -153981, -9168, 3368, -89378, -153968, -9168, 3368,
    ],
    [
        29048, -86234, -152467, -9168, 37656, -86261, -152492, -9168, 37656,
    ],
    [
        29049, -89342, -152479, -9168, -5152, -89311, -152491, -9168, -5152,
    ],
    [
        29049, -86189, -153968, -9168, 29456, -86217, -153956, -9168, 29456,
    ],
];

const TEMPLATE_ID: i32 = 205;
const FRINTEZZA_WAIT_MS: u64 = 60_000;
const RANDOM_SONG_INTERVAL_MS: u64 = 90_000;
const TIME_BETWEEN_DEMON_SPAWNS_MS: u64 = 20_000;
const MAX_DEMONS: usize = 24;

fn param(ctx: &QuestCtx, inst: i32, key: &str) -> i32 {
    ctx.instance_param(inst, key) as i32
}

fn set_param(ctx: &mut QuestCtx, inst: i32, key: &str, value: i32) {
    ctx.set_instance_param(inst, key, i64::from(value));
}

fn broadcast(ctx: &QuestCtx, inst: i32, pkt: &[u8]) {
    instances::broadcast_to_instance(ctx.world, inst, pkt);
}

/// The 11-argument `SpecialCamera`, which passes its `range` as the duration
/// on the wire (the 12-argument form swaps the two).
#[allow(clippy::too_many_arguments)]
fn camera(
    oid: i32,
    force: i32,
    angle1: i32,
    angle2: i32,
    time: i32,
    range: i32,
    duration: i32,
    rel_yaw: i32,
    rel_pitch: i32,
    is_wide: i32,
    rel_angle: i32,
) -> Vec<u8> {
    server_packets::special_camera(
        oid, force, angle1, angle2, time, duration, range, rel_yaw, rel_pitch, is_wide, rel_angle,
        0,
    )
}

fn social(ctx: &QuestCtx, inst: i32, oid: i32, action: i32) {
    broadcast(ctx, inst, &server_packets::social_action(oid, action));
}

/// `MagicSkillUse(caster, target, id, level, hitTime, 0)`.
fn magic_skill_use(
    ctx: &QuestCtx,
    inst: i32,
    caster: i32,
    target: i32,
    id: i32,
    level: i32,
    hit: i32,
) {
    let pos = |oid| crate::game_loop::space::position::pos_of(ctx.world, oid);
    let (Some((cx, cy, cz)), Some((tx, ty, tz))) = (pos(caster), pos(target)) else {
        return;
    };
    let pkt = server_packets::magic_skill_use_raw(
        (caster, cx, cy, cz),
        (target, tx, ty, tz),
        id,
        level,
        hit,
    );
    broadcast(ctx, inst, &pkt);
}

fn prelude_banner(ctx: &QuestCtx, inst: i32) {
    broadcast(
        ctx,
        inst,
        &server_packets::ex_show_screen_message_npc_string(MOURNFUL_CHORALE_PRELUDE, 2, 5000, &[]),
    );
}

fn set_invul(ctx: &mut QuestCtx, oid: i32, on: bool) {
    crate::game_loop::helpers::update_admin_flags(ctx.world, oid, |f| f.invul = on);
}

fn set_immobilized(ctx: &mut QuestCtx, oid: i32, on: bool) {
    if on {
        ctx.world.objects.add_components(&oid, Immobilized);
    } else {
        ctx.world.objects.remove_component::<Immobilized>(&oid);
    }
}

fn set_skills_disabled(ctx: &mut QuestCtx, oid: i32, on: bool) {
    if on {
        ctx.world.objects.add_components(&oid, SkillsDisabled);
    } else {
        ctx.world.objects.remove_component::<SkillsDisabled>(&oid);
    }
}

fn set_random_walking(ctx: &mut QuestCtx, oid: i32, on: bool) {
    ctx.world.objects.add_components(
        &oid,
        crate::game_loop::npc::spawn_scripts::SpawnActivity {
            random_walk: on,
            random_animation: true,
        },
    );
}

fn spawn(ctx: &mut QuestCtx, inst: i32, npc_id: i32, loc: (i32, i32, i32, i32)) -> Option<i32> {
    ctx.spawn_in_instance(inst, npc_id, loc)
}

fn open_doors(ctx: &mut QuestCtx, inst: i32, doors: &[i32]) {
    for &door in doors {
        ctx.open_close_instance_door(inst, door, true);
    }
}

fn alive_npcs(ctx: &QuestCtx, inst: i32, ids: &[i32]) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| ctx.instance_alive_npcs(inst, id))
        .collect()
}

fn delete(ctx: &mut QuestCtx, oid: i32) {
    if oid != 0 {
        ctx.delete_npc_of(oid);
    }
}

/// `playRandomSong`.
fn play_random_song(ctx: &mut QuestCtx, inst: i32) {
    if param(ctx, inst, "isPlayingSong") != 0 {
        return;
    }
    let frintezza = param(ctx, inst, "frintezza");
    set_param(ctx, inst, "isPlayingSong", 1);
    let level = ctx.world.roll(5) + 1;
    broadcast(
        ctx,
        inst,
        &server_packets::ex_show_screen_message_npc_string_effect(
            SKILL_MSG[(level - 1) as usize],
            2,
            4000,
            true,
            &[],
        ),
    );
    let hit_time = crate::game_loop::skills::skill_by_id(ctx.world, SONG_SKILL, level)
        .map_or(0, |s| s.hit_time);
    magic_skill_use(ctx, inst, frintezza, frintezza, SONG_SKILL, level, hit_time);
    for player in ctx.instance_players(inst) {
        ctx.world.objects.add_components(
            &frintezza,
            crate::model::components::combat::TargetRef(Some(player)),
        );
        ctx.npc_do_cast(frintezza, SONG_EFFECT_SKILL, level);
    }
    set_param(ctx, inst, "isPlayingSong", 0);
}

/// `disablePlayers`.
fn disable_players(ctx: &mut QuestCtx, inst: i32) {
    for player in ctx.instance_players(inst) {
        crate::game_loop::combat::abort_attack(ctx.world, player);
        crate::game_loop::skills::cast::abort_cast(ctx.world, player);
        set_skills_disabled(ctx, player, true);
        ctx.clear_player_target(player);
        crate::game_loop::space::position::stop_movement(ctx.world, player);
        set_immobilized(ctx, player, true);
    }
}

/// `enablePlayers`.
fn enable_players(ctx: &mut QuestCtx, inst: i32) {
    for player in ctx.instance_players(inst) {
        set_skills_disabled(ctx, player, false);
        set_immobilized(ctx, player, false);
    }
}

/// `sendPacketX`: members west of `x` get the first shot.
fn send_packet_x(ctx: &QuestCtx, inst: i32, west: &[u8], east: &[u8], x: i32) {
    for player in ctx.instance_players(inst) {
        let is_west = crate::game_loop::space::position::pos_of(ctx.world, player)
            .is_some_and(|(px, _, _)| px < x);
        crate::game_loop::helpers::send_to_player(
            ctx.world,
            player,
            if is_west {
                west.to_vec()
            } else {
                east.to_vec()
            },
        );
    }
}

/// `attackPlayer`: a random living, visible member, else walk to `center`.
fn attack_player(ctx: &mut QuestCtx, inst: i32, npc: i32, center: (i32, i32, i32)) {
    let players: Vec<i32> = ctx
        .instance_players(inst)
        .into_iter()
        .filter(|&p| !ctx.is_oid_dead(p) && !ctx.is_invisible(p))
        .collect();
    if players.is_empty() {
        ctx.npc_move_to(npc, center);
        return;
    }
    let target = players[ctx.world.roll(players.len() as i32) as usize];
    ctx.npc_add_damage_hate(npc, target, 0.0, 500.0);
    crate::game_loop::npc::ai::set_attack_intention(ctx.world, npc);
    ctx.npc_set_running(npc);
}

fn set_demons_active(ctx: &mut QuestCtx, inst: i32, active: bool) {
    for demon in alive_npcs(ctx, inst, &DEMONS) {
        set_immobilized(ctx, demon, !active);
        set_skills_disabled(ctx, demon, !active);
    }
}

/// `killPortraitsAndDemons`.
fn kill_portraits_and_demons(ctx: &mut QuestCtx, inst: i32) {
    for demon in alive_npcs(ctx, inst, &DEMONS) {
        ctx.npc_do_die(demon, 0);
    }
    ctx.set_instance_int_list(inst, "demons", Vec::new());
    for portrait in alive_npcs(ctx, inst, &PORTRAITS) {
        ctx.npc_do_die(portrait, 0);
    }
    ctx.set_instance_int_list(inst, "portraits", Vec::new());
    ctx.set_instance_int_list(inst, "portraitIdx", Vec::new());
}

/// `player.teleToLocation(loc, world)`.
fn teleport_into(ctx: &mut QuestCtx, player: i32, inst: i32, (x, y, z): (i32, i32, i32)) {
    if crate::game_loop::helpers::instance_of(ctx.world, player) == inst {
        crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
    } else {
        instances::enter_at(ctx.world, player, inst, Some((x, y, z)));
    }
}

/// `enterInstance` with this script's `onEnter`: a member coming back after
/// the route opened lands in Frintezza's room.
fn enter(ctx: &mut QuestCtx) {
    let player = ctx.player;
    let reentry = ctx.world.instances.allowed_instance_of(player);
    if let Some(inst) = ctx.enter_instance(TEMPLATE_ID)
        && reentry == Some(inst)
        && ctx.instance_status(inst) > 3
    {
        teleport_into(ctx, player, inst, ENTER_TELEPORT_FRINTEZZA_ROOM);
    }
}

/// The intro and fight events, which run on the player's instance.
fn player_event(ctx: &mut QuestCtx, inst: i32, event: &str) {
    let player = ctx.player;
    let p = |ctx: &QuestCtx, key: &str| param(ctx, inst, key);
    match event {
        "FRINTEZZA_INTRO_START" => {
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_1", 17_000, 0, player, false);
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_2", 20_000, 0, player, false);
            broadcast(
                ctx,
                inst,
                &server_packets::earthquake(-87784, -155083, -9087, 45, 27),
            );
        }
        "FRINTEZZA_INTRO_1" => {
            spawn(ctx, inst, CUBE, (-87904, -141296, -9168, 0));
        }
        "FRINTEZZA_INTRO_2" => {
            let frintezza_dummy =
                spawn(ctx, inst, DUMMY, (-87784, -155083, -9087, 16048)).unwrap_or(0);
            set_param(ctx, inst, "frintezzaDummy", frintezza_dummy);
            let overhead = spawn(ctx, inst, DUMMY, (-87784, -153298, -9175, 16384)).unwrap_or(0);
            if let Some(c) = ctx
                .world
                .objects
                .get_component_mut::<crate::model::components::space::Collision>(&overhead)
            {
                c.height = 600.0;
            }
            // `broadcastPacket(world, new NpcInfo(overheadDummy))`: one packet
            // each member writes in its own language.
            let members: Vec<i32> = ctx
                .world
                .instances
                .get(inst)
                .map(|i| i.members.keys().copied().collect())
                .unwrap_or_default();
            for member in members {
                let lang = crate::game_loop::social::lang::client_lang(ctx.world, member);
                if let Some(pkt) =
                    crate::game_loop::space::visibility::npc_info_plain(ctx.world, overhead, lang)
                {
                    crate::game_loop::helpers::send_to_player(ctx.world, member, pkt);
                }
            }
            set_param(ctx, inst, "overheadDummy", overhead);
            let portrait_dummy1 =
                spawn(ctx, inst, DUMMY, (-89566, -153168, -9165, 16048)).unwrap_or(0);
            set_param(ctx, inst, "portraitDummy1", portrait_dummy1);
            let portrait_dummy3 =
                spawn(ctx, inst, DUMMY, (-86004, -153168, -9165, 16048)).unwrap_or(0);
            set_param(ctx, inst, "portraitDummy3", portrait_dummy3);
            let scarlet_dummy =
                spawn(ctx, inst, DUMMY2, (-87784, -153298, -9175, 16384)).unwrap_or(0);
            set_param(ctx, inst, "scarletDummy", scarlet_dummy);
            disable_players(ctx, inst);
            broadcast(
                ctx,
                inst,
                &camera(overhead, 0, 75, 89, 0, 100, 0, 0, 1, 0, 0),
            );
            broadcast(
                ctx,
                inst,
                &camera(overhead, 300, 90, 10, 6500, 7000, 0, 0, 1, 0, 0),
            );
            let frintezza =
                spawn(ctx, inst, FRINTEZZA, (-87780, -155086, -9080, 16384)).unwrap_or(0);
            set_immobilized(ctx, frintezza, true);
            set_invul(ctx, frintezza, true);
            set_skills_disabled(ctx, frintezza, true);
            set_param(ctx, inst, "frintezza", frintezza);
            let mut demons = Vec::new();
            for s in PORTRAIT_SPAWNS {
                if let Some(demon) = spawn(ctx, inst, s[0] + 2, (s[5], s[6], s[7], s[8])) {
                    set_immobilized(ctx, demon, true);
                    set_skills_disabled(ctx, demon, true);
                    demons.push(demon);
                }
            }
            ctx.set_instance_int_list(inst, "demons", demons);
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_3", 6500, 0, player, false);
        }
        "FRINTEZZA_INTRO_3" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "frintezzaDummy"),
                    1800,
                    90,
                    8,
                    6500,
                    7000,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_4", 900, 0, player, false);
        }
        "FRINTEZZA_INTRO_4" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "frintezzaDummy"),
                    140,
                    90,
                    10,
                    2500,
                    4500,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_5", 4000, 0, player, false);
        }
        "FRINTEZZA_INTRO_5" => {
            let f = p(ctx, "frintezza");
            broadcast(ctx, inst, &camera(f, 40, 75, 10, 0, 1000, 0, 0, 1, 0, 0));
            broadcast(ctx, inst, &camera(f, 40, 75, 10, 0, 12000, 0, 0, 1, 0, 0));
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_6", 1350, 0, player, false);
        }
        "FRINTEZZA_INTRO_6" => {
            social(ctx, inst, p(ctx, "frintezza"), 2);
            delete(ctx, p(ctx, "frintezzaDummy"));
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_7", 8000, 0, player, false);
        }
        "FRINTEZZA_INTRO_7" => {
            let demons = ctx.instance_int_list(inst, "demons");
            for i in [1, 2] {
                if let Some(&d) = demons.get(i) {
                    social(ctx, inst, d, 1);
                }
            }
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_8", 400, 0, player, false);
        }
        "FRINTEZZA_INTRO_8" => {
            let demons = ctx.instance_int_list(inst, "demons");
            for i in [0, 3] {
                if let Some(&d) = demons.get(i) {
                    social(ctx, inst, d, 1);
                }
            }
            let (d1, d3) = (p(ctx, "portraitDummy1"), p(ctx, "portraitDummy3"));
            send_packet_x(
                ctx,
                inst,
                &camera(d1, 1000, 118, 0, 0, 1000, 0, 0, 1, 0, 0),
                &camera(d3, 1000, 62, 0, 0, 1000, 0, 0, 1, 0, 0),
                -87784,
            );
            send_packet_x(
                ctx,
                inst,
                &camera(d1, 1000, 118, 0, 0, 10000, 0, 0, 1, 0, 0),
                &camera(d3, 1000, 62, 0, 0, 10000, 0, 0, 1, 0, 0),
                -87784,
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_9", 2000, 0, player, false);
        }
        "FRINTEZZA_INTRO_9" => {
            let f = p(ctx, "frintezza");
            broadcast(ctx, inst, &camera(f, 240, 90, 0, 0, 1000, 0, 0, 1, 0, 0));
            broadcast(
                ctx,
                inst,
                &camera(f, 240, 90, 25, 5500, 10000, 0, 0, 1, 0, 0),
            );
            social(ctx, inst, f, 3);
            delete(ctx, p(ctx, "portraitDummy1"));
            delete(ctx, p(ctx, "portraitDummy3"));
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_10", 4500, 0, player, false);
        }
        "FRINTEZZA_INTRO_10" => {
            broadcast(
                ctx,
                inst,
                &camera(p(ctx, "frintezza"), 100, 195, 35, 0, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_11", 700, 0, player, false);
        }
        "FRINTEZZA_INTRO_11" => {
            broadcast(
                ctx,
                inst,
                &camera(p(ctx, "frintezza"), 100, 195, 35, 0, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_12", 1300, 0, player, false);
        }
        "FRINTEZZA_INTRO_12" => {
            let f = p(ctx, "frintezza");
            prelude_banner(ctx, inst);
            broadcast(
                ctx,
                inst,
                &camera(f, 120, 180, 45, 1500, 10000, 0, 0, 1, 0, 0),
            );
            magic_skill_use(ctx, inst, f, f, PRELUDE_SKILL, 1, 34000);
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_13", 1500, 0, player, false);
        }
        "FRINTEZZA_INTRO_13" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "frintezza"),
                    520,
                    135,
                    45,
                    8000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_14", 7500, 0, player, false);
        }
        "FRINTEZZA_INTRO_14" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "frintezza"),
                    1500,
                    110,
                    25,
                    10000,
                    13000,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_15", 9500, 0, player, false);
        }
        "FRINTEZZA_INTRO_15" => {
            let (overhead, scarlet_dummy) = (p(ctx, "overheadDummy"), p(ctx, "scarletDummy"));
            broadcast(
                ctx,
                inst,
                &camera(overhead, 930, 160, 10, 0, 1000, 0, 0, 1, 0, 0),
            );
            broadcast(
                ctx,
                inst,
                &camera(overhead, 1000, 180, 0, 0, 10000, 0, 0, 1, 0, 0),
            );
            magic_skill_use(ctx, inst, scarlet_dummy, overhead, INTRO_SKILL, 1, 5800);
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_16", 5000, 0, player, false);
        }
        "FRINTEZZA_INTRO_16" => {
            let scarlet = spawn(ctx, inst, SCARLET1, (-87789, -153295, -9176, 16384)).unwrap_or(0);
            set_param(ctx, inst, "activeScarlet", scarlet);
            if let Some(n) = ctx
                .world
                .objects
                .get_component_mut::<crate::model::npc::Npc>(&scarlet)
            {
                n.rhand_override = Some(FIRST_SCARLET_WEAPON);
            }
            set_invul(ctx, scarlet, true);
            set_immobilized(ctx, scarlet, true);
            set_skills_disabled(ctx, scarlet, true);
            social(ctx, inst, scarlet, 3);
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "scarletDummy"),
                    800,
                    180,
                    10,
                    1000,
                    10000,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_17", 2100, 0, player, false);
        }
        "FRINTEZZA_INTRO_17" => {
            broadcast(
                ctx,
                inst,
                &camera(p(ctx, "activeScarlet"), 300, 60, 8, 0, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_18", 2000, 0, player, false);
        }
        "FRINTEZZA_INTRO_18" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "activeScarlet"),
                    500,
                    90,
                    10,
                    3000,
                    5000,
                    0,
                    0,
                    1,
                    0,
                    0,
                ),
            );
            set_param(ctx, inst, "isPlayingSong", 0);
            play_random_song(ctx, inst);
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_19", 3000, 0, player, false);
        }
        "FRINTEZZA_INTRO_19" => {
            let mut portraits = Vec::new();
            let mut indexes = Vec::new();
            for (i, s) in PORTRAIT_SPAWNS.iter().enumerate() {
                if let Some(portrait) = spawn(ctx, inst, s[0], (s[1], s[2], s[3], s[4])) {
                    portraits.push(portrait);
                    indexes.push(i as i32);
                }
            }
            ctx.set_instance_int_list(inst, "portraits", portraits);
            ctx.set_instance_int_list(inst, "portraitIdx", indexes);
            delete(ctx, p(ctx, "overheadDummy"));
            delete(ctx, p(ctx, "scarletDummy"));
            ctx.start_quest_timer_for("FRINTEZZA_INTRO_20", 2000, 0, player, false);
        }
        "FRINTEZZA_INTRO_20" => {
            let (frintezza, scarlet) = (p(ctx, "frintezza"), p(ctx, "activeScarlet"));
            for demon in ctx.instance_int_list(inst, "demons") {
                set_immobilized(ctx, demon, false);
                set_skills_disabled(ctx, demon, false);
            }
            set_invul(ctx, scarlet, false);
            set_immobilized(ctx, scarlet, false);
            set_skills_disabled(ctx, scarlet, false);
            ctx.npc_set_running(scarlet);
            ctx.npc_do_cast(scarlet, INTRO_SKILL, 1);
            set_skills_disabled(ctx, frintezza, false);
            ctx.world.objects.add_components(&frintezza, CoreAiDisabled);
            set_invul(ctx, frintezza, true);
            enable_players(ctx, inst);
            ctx.start_quest_timer_for(
                "PLAY_RANDOM_SONG",
                RANDOM_SONG_INTERVAL_MS,
                frintezza,
                0,
                false,
            );
            ctx.start_quest_timer_for(
                "SPAWN_DEMONS",
                TIME_BETWEEN_DEMON_SPAWNS_MS,
                0,
                player,
                false,
            );
        }
        "SPAWN_DEMONS" => {
            let portraits = ctx.instance_int_list(inst, "portraitIdx");
            if !portraits.is_empty() {
                let mut demons = ctx.instance_int_list(inst, "demons");
                for i in portraits {
                    if demons.len() > MAX_DEMONS {
                        break;
                    }
                    let s = PORTRAIT_SPAWNS[i as usize];
                    if let Some(demon) = spawn(ctx, inst, s[0] + 2, (s[5], s[6], s[7], s[8])) {
                        demons.push(demon);
                    }
                }
                ctx.set_instance_int_list(inst, "demons", demons);
                ctx.start_quest_timer_for(
                    "SPAWN_DEMONS",
                    TIME_BETWEEN_DEMON_SPAWNS_MS,
                    0,
                    player,
                    false,
                );
            }
        }
        "SCARLET_SECOND_MORPH" => {
            disable_players(ctx, inst);
            set_demons_active(ctx, inst, false);
            let (scarlet, frintezza) = (p(ctx, "activeScarlet"), p(ctx, "frintezza"));
            crate::game_loop::combat::abort_attack(ctx.world, scarlet);
            crate::game_loop::skills::cast::abort_cast(ctx.world, scarlet);
            set_invul(ctx, scarlet, true);
            set_immobilized(ctx, scarlet, true);
            set_skills_disabled(ctx, scarlet, true);
            ctx.cancel_timer("PLAY_RANDOM_SONG", frintezza, 0);
            broadcast(ctx, inst, &server_packets::magic_skill_canceld(frintezza));
            ctx.start_quest_timer_for(
                "PLAY_RANDOM_SONG",
                RANDOM_SONG_INTERVAL_MS,
                frintezza,
                0,
                false,
            );
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_1", 2000, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_1" => {
            let f = p(ctx, "frintezza");
            social(ctx, inst, f, 4);
            broadcast(ctx, inst, &camera(f, 250, 120, 15, 0, 1000, 0, 0, 1, 0, 0));
            broadcast(ctx, inst, &camera(f, 250, 120, 15, 0, 10000, 0, 0, 1, 0, 0));
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_2", 7000, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_2" => {
            let f = p(ctx, "frintezza");
            prelude_banner(ctx, inst);
            broadcast(
                ctx,
                inst,
                &camera(f, 500, 70, 15, 3000, 10000, 0, 0, 1, 0, 0),
            );
            magic_skill_use(ctx, inst, f, f, PRELUDE_SKILL, 1, 34000);
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_3", 3000, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_3" => {
            broadcast(
                ctx,
                inst,
                &camera(
                    p(ctx, "frintezza"),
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
                ),
            );
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_4", 3000, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_4" => {
            let scarlet = p(ctx, "activeScarlet");
            let (x, y, z, heading) = ctx.npc_location(scarlet).unwrap_or_default();
            let degrees = (f64::from(heading) / 182.044444444) as i32;
            let new_heading = if heading < 32768 {
                (180 - degrees).abs()
            } else {
                (540 - degrees).abs()
            };
            for (key, v) in [
                ("scarletX", x),
                ("scarletY", y),
                ("scarletZ", z),
                ("scarletHeading", heading),
            ] {
                set_param(ctx, inst, key, v);
            }
            set_param(ctx, inst, "newHeading", new_heading);
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 250, new_heading, 12, 0, 1000, 0, 0, 1, 0, 0),
            );
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 250, new_heading, 12, 0, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_5", 500, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_5" => {
            let scarlet = p(ctx, "activeScarlet");
            let new_heading = p(ctx, "newHeading");
            ctx.npc_do_die(scarlet, scarlet);
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 450, new_heading, 14, 8000, 8000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_6", 6250, 0, player, false);
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_7", 7200, 0, player, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_6" => delete(ctx, p(ctx, "activeScarlet")),
        "SCARLET_SECOND_MORPH_CAMERA_7" => {
            let new_heading = p(ctx, "newHeading");
            let loc = (
                p(ctx, "scarletX"),
                p(ctx, "scarletY"),
                p(ctx, "scarletZ"),
                p(ctx, "scarletHeading"),
            );
            let scarlet = spawn(ctx, inst, SCARLET2, loc).unwrap_or(0);
            set_param(ctx, inst, "activeScarlet", scarlet);
            if let Some(n) = ctx
                .world
                .objects
                .get_component_mut::<crate::model::npc::Npc>(&scarlet)
            {
                n.lhand_override = Some(SECOND_SCARLET_WEAPON);
            }
            set_invul(ctx, scarlet, true);
            set_immobilized(ctx, scarlet, true);
            set_skills_disabled(ctx, scarlet, true);
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 450, new_heading, 12, 500, 14000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_8", 8100, scarlet, 0, false);
        }
        "FINISH_CAMERA_3" => {
            let f = p(ctx, "frintezza");
            broadcast(ctx, inst, &camera(f, 100, 120, 5, 0, 7000, 0, 0, 1, 0, 0));
            broadcast(
                ctx,
                inst,
                &camera(f, 100, 90, 5, 5000, 15000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FINISH_CAMERA_4", 7000, 0, player, false);
        }
        "FINISH_CAMERA_4" => {
            broadcast(
                ctx,
                inst,
                &camera(p(ctx, "frintezza"), 900, 90, 25, 7000, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FINISH_CAMERA_5", 9000, 0, player, false);
        }
        "FINISH_CAMERA_5" => {
            open_doors(ctx, inst, &FIRST_ROOM_DOORS);
            open_doors(ctx, inst, &FIRST_ROUTE_DOORS);
            open_doors(ctx, inst, &SECOND_ROOM_DOORS);
            open_doors(ctx, inst, &SECOND_ROUTE_DOORS);
            enable_players(ctx, inst);
        }
        _ => {}
    }
}

/// The events that run on an NPC's instance.
fn npc_event(ctx: &mut QuestCtx, inst: i32, event: &str) {
    let npc = ctx.npc;
    let player = ctx.player;
    match event {
        "PLAY_RANDOM_SONG" => {
            let frintezza = param(ctx, inst, "frintezza");
            play_random_song(ctx, inst);
            ctx.start_quest_timer_for(
                "PLAY_RANDOM_SONG",
                RANDOM_SONG_INTERVAL_MS,
                frintezza,
                0,
                false,
            );
        }
        "SCARLET_FIRST_MORPH" => {
            ctx.npc_do_cast(npc, FIRST_MORPH_SKILL, 1);
            play_random_song(ctx, inst);
        }
        "SCARLET_SECOND_MORPH_CAMERA_8" => {
            social(ctx, inst, npc, 2);
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH_CAMERA_9", 9000, npc, 0, false);
        }
        "SCARLET_SECOND_MORPH_CAMERA_9" => {
            set_invul(ctx, npc, false);
            set_immobilized(ctx, npc, false);
            set_skills_disabled(ctx, npc, false);
            enable_players(ctx, inst);
            set_demons_active(ctx, inst, true);
            play_random_song(ctx, inst);
        }
        "FINISH_CAMERA_1" => {
            let scarlet = param(ctx, inst, "activeScarlet");
            let frintezza = param(ctx, inst, "frintezza");
            let new_heading = param(ctx, inst, "newHeading");
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 300, new_heading - 180, 5, 0, 7000, 0, 0, 1, 0, 0),
            );
            broadcast(
                ctx,
                inst,
                &camera(scarlet, 200, new_heading, 85, 4000, 10000, 0, 0, 1, 0, 0),
            );
            ctx.start_quest_timer_for("FINISH_CAMERA_2", 7400, frintezza, player, false);
            ctx.start_quest_timer_for("FINISH_CAMERA_3", 7500, 0, player, false);
        }
        "FINISH_CAMERA_2" => {
            let frintezza = param(ctx, inst, "frintezza");
            ctx.npc_do_die(frintezza, player);
        }
        _ => {}
    }
}

/// `ai/bosses/Frintezza/LastImperialTomb`.
pub struct LastImperialTomb;

const KILL_IDS: [i32; 17] = [
    HALL_ALARM,
    DARK_CHOIR_PLAYER,
    18329,
    18330,
    18331,
    18332,
    HALL_KEEPER_SUICIDAL_SOLDIER,
    18334,
    18335,
    18336,
    18337,
    18338,
    SCARLET2,
    29048,
    29049,
    29050,
    29051,
];

impl QuestScript for LastImperialTomb {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LastImperialTomb"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Frintezza"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GUIDE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GUIDE, CUBE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SCARLET1]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &PORTRAITS
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_IDS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[HALL_ALARM, DUMMY, DUMMY2]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[HALL_KEEPER_SUICIDAL_SOLDIER]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == GUIDE {
            enter(ctx);
            None
        } else {
            Some("31843.htm".to_string())
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let player = ctx.player;
        match event {
            "ENTER" => enter(ctx),
            "TELEPORT_IN" => {
                if let Some(inst) = ctx.world.instances.allowed_instance_of(player) {
                    teleport_into(ctx, player, inst, (-87708, -151869, -9172));
                }
            }
            "TELEPORT_OUT" => {
                if let Some(inst) = ctx.world.instances.allowed_instance_of(player) {
                    ctx.eject_player(inst, player);
                }
            }
            "PLAY_RANDOM_SONG"
            | "SCARLET_FIRST_MORPH"
            | "SCARLET_SECOND_MORPH_CAMERA_8"
            | "SCARLET_SECOND_MORPH_CAMERA_9"
            | "FINISH_CAMERA_1"
            | "FINISH_CAMERA_2" => {
                let inst = ctx.npc_instance();
                if ctx.npc != 0 && inst != 0 {
                    npc_event(ctx, inst, event);
                }
            }
            _ => {
                let inst = ctx.player_instance();
                if player != 0 && inst != 0 {
                    player_event(ctx, inst, event);
                }
            }
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        set_random_walking(ctx, npc, false);
        set_immobilized(ctx, npc, true);
        if ctx.npc_id == HALL_ALARM {
            ctx.world.objects.add_components(&npc, CoreAiDisabled);
        } else {
            set_invul(ctx, npc, true);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let ratio = ctx.npc_hp_ratio();
        if ctx.npc_script_value() == 0 && ratio < 0.80 {
            ctx.set_npc_script_value(1);
            ctx.start_quest_timer_for("SCARLET_FIRST_MORPH", 1000, npc, 0, false);
        }
        if ctx.npc_script_value() == 1 && ratio < 0.20 {
            ctx.set_npc_script_value(2);
            let attacker = ctx.player;
            ctx.start_quest_timer_for("SCARLET_SECOND_MORPH", 1000, 0, attacker, false);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == DEWDROP_OF_DESTRUCTION {
            let (npc, attacker) = (ctx.npc, ctx.player);
            ctx.npc_do_die(npc, attacker);
        }
    }

    fn on_spell_finished(&self, _ctx: &mut QuestCtx, _skill_id: i32) {
        // `if (skill.isSuicideAttack()) onKill(npc, null, false)`: the null
        // killer throws on its first line, so nothing happens.
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, npc_id, killer) = (ctx.npc, ctx.npc_id, ctx.player);
        let inst = ctx.player_instance();
        if killer == 0 || inst == 0 {
            return;
        }
        if npc_id == HALL_ALARM && ctx.instance_status(inst) == 0 {
            ctx.set_instance_status(inst, 1);
            ctx.spawn_instance_group(inst, "room1");
            let monsters = alive_npcs(ctx, inst, &MONSTERS_FIRST_ROOM);
            set_param(ctx, inst, "monstersCount", monsters.len() as i32);
            open_doors(ctx, inst, &FIRST_ROOM_DOORS);
            for monster in monsters {
                attack_player(ctx, inst, monster, FIRST_ROOM_CENTER);
            }
        } else if npc_id == SCARLET2 {
            let frintezza = param(ctx, inst, "frintezza");
            ctx.cancel_timer("PLAY_RANDOM_SONG", frintezza, 0);
            broadcast(ctx, inst, &server_packets::magic_skill_canceld(frintezza));
            ctx.start_quest_timer_for("FINISH_CAMERA_1", 500, npc, killer, false);
            kill_portraits_and_demons(ctx, inst);
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(inst, delay);
        } else if DEMONS.contains(&npc_id) {
            let mut demons = ctx.instance_int_list(inst, "demons");
            demons.retain(|&d| d != npc);
            ctx.set_instance_int_list(inst, "demons", demons);
        } else if PORTRAITS.contains(&npc_id) {
            let portraits = ctx.instance_int_list(inst, "portraits");
            let indexes = ctx.instance_int_list(inst, "portraitIdx");
            let (kept, kept_idx): (Vec<i32>, Vec<i32>) = portraits
                .into_iter()
                .zip(indexes)
                .filter(|&(p, _)| p != npc)
                .unzip();
            ctx.set_instance_int_list(inst, "portraits", kept);
            ctx.set_instance_int_list(inst, "portraitIdx", kept_idx);
        } else {
            let kill_count = param(ctx, inst, "monstersCount") - 1;
            set_param(ctx, inst, "monstersCount", kill_count);
            if kill_count <= 0 {
                match ctx.instance_status(inst) {
                    1 => {
                        ctx.set_instance_status(inst, 2);
                        ctx.spawn_instance_group(inst, "room2_part1");
                        let monsters = alive_npcs(ctx, inst, &[DARK_CHOIR_PLAYER]);
                        set_param(ctx, inst, "monstersCount", monsters.len() as i32);
                        open_doors(ctx, inst, &FIRST_ROUTE_DOORS);
                    }
                    2 => {
                        ctx.set_instance_status(inst, 3);
                        ctx.spawn_instance_group(inst, "room2_part2");
                        let monsters = alive_npcs(ctx, inst, &MONSTERS_SECOND_ROOM);
                        set_param(ctx, inst, "monstersCount", monsters.len() as i32);
                        open_doors(ctx, inst, &SECOND_ROOM_DOORS);
                        for monster in monsters {
                            attack_player(ctx, inst, monster, SECOND_ROOM_CENTER);
                        }
                    }
                    3 => {
                        ctx.set_instance_status(inst, 4);
                        open_doors(ctx, inst, &SECOND_ROUTE_DOORS);
                        ctx.start_quest_timer_for(
                            "FRINTEZZA_INTRO_START",
                            FRINTEZZA_WAIT_MS,
                            0,
                            killer,
                            false,
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}
