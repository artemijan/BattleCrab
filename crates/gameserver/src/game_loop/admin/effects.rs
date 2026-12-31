use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{nth_arg, object_name};
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client, send_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::npc;
use crate::game_loop::npc::is_creature;
use crate::game_loop::session::ClientSession;
use crate::game_loop::space::distance::within_2d_xy;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Position;
use network::server_packets::{self, sm_ids};

fn perform_social(world: &World, action: i32, target: i32, gm_client_id: u32) -> bool {
    if !is_creature(world, target) {
        return false;
    }
    let is_npc = world
        .objects
        .has_component::<data::model::npc::Npc>(&target);
    if is_npc && !(1..=20).contains(&action) {
        send_sm_bare_to_client(world, gm_client_id, sm_ids::NOTHING_HAPPENED);
        return false;
    }
    if !is_npc && (action < 2 || (action > 18 && action != server_packets::SOCIAL_ACTION_LEVEL_UP))
    {
        send_sm_bare_to_client(world, gm_client_id, sm_ids::NOTHING_HAPPENED);
        return false;
    }
    let packet = server_packets::social_action(target, action);
    broadcast::broadcast_including_self(world, target, &packet);
    true
}

pub(super) fn admin_social(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    match args.len() {
        2 => {
            let Some(social) = args[0].parse::<i32>().ok() else {
                return;
            };
            let who = args[1];
            if let Some(pid) = find_online_player(world, who) {
                if perform_social(world, social, pid, client_id) {
                    let name = object_name(world, pid);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} was affected by your request."),
                    );
                }
            } else if let Ok(radius) = who.parse::<i32>() {
                let Some(center) = maybe_position(world, object_id) else {
                    return;
                };
                for oid in creatures_in_range(world, &center, radius, object_id) {
                    perform_social(world, social, oid, client_id);
                }
                send_message(
                    world,
                    client_id,
                    &format!("{radius} units radius affected by your request."),
                );
            } else {
                send_message(world, client_id, "Incorrect parameter");
            }
        }
        1 => {
            let Some(social) = args[0].parse::<i32>().ok() else {
                return;
            };
            let target = target::current(world, object_id).unwrap_or(object_id);
            if perform_social(world, social, target, client_id) {
                let name = object_name(world, target);
                send_message(
                    world,
                    client_id,
                    &format!("{name} was affected by your request."),
                );
            } else {
                send_sm_bare_to_client(world, client_id, sm_ids::NOTHING_HAPPENED);
            }
        }
        _ => send_message(
            world,
            client_id,
            "Usage: //social <social_id> [player_name|radius]",
        ),
    }
}

fn creatures_in_range(world: &World, center: &Position, radius: i32, exclude: i32) -> Vec<i32> {
    let r = f64::from(radius);
    let mut out = Vec::new();
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs {
            let oid = s.player_object_id();
            if oid == exclude {
                continue;
            }
            if within_2d_xy(world, oid, center.x, center.y, r) {
                out.push(oid);
            }
        }
    }
    let region = data::model::region::region_of(center.x, center.y, center.z);
    for oid in world.npcs_visible_from(region) {
        if within_2d_xy(world, oid, center.x, center.y, r) {
            out.push(oid);
        }
    }
    out
}

pub(super) fn admin_effect(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(skill_id) = nth_arg::<i32>(args, 0) else {
        send_message(
            world,
            client_id,
            "Usage: //effect skill [level | level hittime]",
        );
        return;
    };
    let level = nth_arg::<i32>(args, 1).unwrap_or(1);
    let hit_time = nth_arg::<i32>(args, 2).unwrap_or(1);
    let source = target::current(world, object_id).unwrap_or(object_id);
    if !is_creature(world, source) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    let Some((src_pos, gm_pos)) = positions_of(world, source, object_id) else {
        return;
    };
    let packet = server_packets::magic_skill_use_raw(
        (source, src_pos.x, src_pos.y, src_pos.z),
        (object_id, gm_pos.x, gm_pos.y, gm_pos.z),
        skill_id,
        level,
        hit_time,
        0,
        crate::game_loop::skills::cast::skill_world_position(world, source),
    );
    broadcast::broadcast_including_self(world, source, &packet);
    let name = object_name(world, source);
    send_message(
        world,
        client_id,
        &format!("{name} performs MSU {skill_id}/{level} by your request."),
    );
}

pub(super) fn admin_earthquake(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let (Some(intensity), Some(duration)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1))
    else {
        send_message(
            world,
            client_id,
            "Usage: //earthquake <intensity> <duration>",
        );
        return;
    };
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let packet = server_packets::earthquake(pos.x, pos.y, pos.z, intensity, duration);
    broadcast::broadcast_including_self(world, object_id, &packet);
}

pub(super) fn admin_atmosphere(world: &mut World, client_id: u32, args: &[&str]) {
    let usage = "Usage: //atmosphere <signsky dawn|dusk>|<sky day|night|red> <duration>";
    let (Some(&kind), Some(&state), Some(duration)) =
        (args.first(), args.get(1), nth_arg::<i32>(args, 2))
    else {
        send_message(world, client_id, usage);
        return;
    };
    if kind != "sky" {
        send_message(world, client_id, usage);
        return;
    }
    let packet = {
        match state {
            "night" => Some(server_packets::sun_set()),
            "day" => Some(server_packets::sun_rise()),
            "red" => Some(server_packets::ex_red_sky(if duration != 0 {
                duration
            } else {
                10
            })),
            _ => None,
        }
    };
    if let Some(packet) = packet {
        world.broadcast_to_all_online(&packet);
    }
}

pub(super) fn admin_play_sound(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(sound) = full.get(17..) else {
        send_message(world, client_id, "Usage: //play_sound <soundname>");
        return;
    };
    let packet = server_packets::play_sound(sound);
    broadcast::broadcast_including_self(world, object_id, &packet);
    send_message(world, client_id, &format!("Playing {sound}."));
}

pub(super) fn admin_setteam(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    close: bool,
) {
    let usage = if close {
        "Usage: //setteam_close <none|blue|red> [radius]"
    } else {
        "Usage: //setteam <none|blue|red>"
    };
    let Some(team) = args.first().and_then(|v| match v.to_lowercase().as_str() {
        "none" => Some(0u8),
        "blue" => Some(1),
        "red" => Some(2),
        _ => None,
    }) else {
        send_message(world, client_id, usage);
        return;
    };
    let targets: Vec<i32> = if close {
        let radius = match args.get(1) {
            None => 400.0,
            Some(r) => {
                if let Ok(r) = r.parse::<i32>() {
                    f64::from(r)
                } else {
                    send_message(world, client_id, usage);
                    return;
                }
            }
        };
        let Some(origin) = maybe_position(world, object_id) else {
            return;
        };
        players_in_radius(world, &origin, radius)
            .into_iter()
            .filter(|&p| p != object_id)
            .collect()
    } else {
        let Some(target) = target::current(world, object_id) else {
            send_message(world, client_id, usage);
            return;
        };
        if !is_creature(world, target) {
            return;
        }
        vec![target]
    };
    for target in targets {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
            p.team = team;
            crate::game_loop::character::player_info::broadcast_user_info(world, target);
            crate::game_loop::servitor::broadcast_team_to_summons(world, target);
        } else if let Some(n) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&target)
        {
            n.team = team;
            npc::introduce_npc(world, target);
        }
    }
}

pub(super) fn admin_clearteams(world: &mut World, object_id: i32) {
    let Some(origin) = maybe_position(world, object_id) else {
        return;
    };
    let targets = players_in_radius(world, &origin, 10_000.0);
    for target in targets {
        if let Some(p) = world.objects.get_component_mut::<Player>(&target)
            && p.team != 0
        {
            p.team = 0;
            crate::game_loop::character::player_info::broadcast_user_info(world, target);
            crate::game_loop::servitor::broadcast_team_to_summons(world, target);
        }
    }
}

fn players_in_radius(world: &World, origin: &Position, radius: f64) -> Vec<i32> {
    world
        .in_game_player_oids()
        .filter(|&oid| within_2d_xy(world, oid, origin.x, origin.y, radius))
        .collect()
}

pub(super) fn admin_settargetable(world: &mut World, object_id: i32) {
    let mut flags = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.untargetable = !flags.untargetable;
    world.objects.add_components(&object_id, flags);
    if flags.untargetable {
        let mut holders =
            crate::game_loop::combat::target::release_target_holders(world, object_id);
        holders.extend(crate::game_loop::npc::ai::hate::release_npc_target_holders(
            world, object_id,
        ));
        for holder in holders {
            crate::game_loop::combat::abort_attack(world, holder);
            crate::game_loop::skills::cast::abort_cast(world, holder);
        }
    }
}

/// Type 1 draws PARALYZE, anything else `FLESH_STONE`; `_all` always draws
/// PARALYZE and passes over GMs.
pub(super) fn admin_para(world: &mut World, object_id: i32, args: &[&str], on: bool, all: bool) {
    let ave_name = if all || args.first().copied().unwrap_or("1") == "1" {
        "PARALYZE"
    } else {
        "FLESH_STONE"
    };
    let ave = data::model::skill::abnormal::abnormal_visual_client_id(ave_name).expect("known AVE");
    let targets: Vec<i32> = if all {
        let Some(origin) = maybe_position(world, object_id) else {
            return;
        };
        players_in_radius(world, &origin, 10_000.0)
            .into_iter()
            .filter(|&p| !on || !crate::game_loop::helpers::is_gm(world, p))
            .collect()
    } else {
        match target::current(world, object_id).filter(|&t| is_creature(world, t)) {
            Some(t) => vec![t],
            None => return,
        }
    };
    for target in &targets {
        if on {
            crate::game_loop::combat::abort_attack(world, *target);
            crate::game_loop::skills::cast::abort_cast(world, *target);
            crate::game_loop::space::position::stop_move_at(world, *target, None);
            crate::game_loop::combat::on_action_blocked(world, *target);
        }
        let mut flags = world
            .objects
            .get_component::<data::model::components::player::AdminFlags>(target)
            .copied()
            .unwrap_or_default();
        flags.paralyzed = on;
        world.objects.add_components(target, flags);
        set_admin_visual(world, *target, ave, on);
        // The owner needs its own `ExUserInfoAbnormalVisualEffect`: `UserInfo`
        // alone shows no visual.
        super::flags::push_admin_visuals(world, *target);
    }
}

pub(super) fn admin_bighead(world: &mut World, object_id: i32, on: bool) {
    let ave =
        data::model::skill::abnormal::abnormal_visual_client_id("BIG_HEAD").expect("known AVE");
    let Some(target) = target::current(world, object_id).filter(|&t| is_creature(world, t)) else {
        return;
    };
    set_admin_visual(world, target, ave, on);
    super::flags::push_admin_visuals(world, target);
}

fn set_admin_visual(world: &mut World, target: i32, ave: i16, on: bool) {
    use data::model::components::player::AdminVisuals;
    match world.objects.get_component_mut::<AdminVisuals>(&target) {
        Some(v) => {
            if on {
                if !v.0.contains(&ave) {
                    v.0.push(ave);
                }
            } else {
                v.0.retain(|&x| x != ave);
            }
        }
        None if on => {
            world
                .objects
                .add_components(&target, AdminVisuals(vec![ave]));
        }
        None => {}
    }
}

const MOVIES: &[(i32, bool)] = &[
    (1, true),
    (2, true),
    (3, true),
    (4, true),
    (5, true),
    (6, true),
    (7, true),
    (8, true),
    (9, true),
    (10, true),
    (11, true),
    (12, true),
    (13, true),
    (14, true),
    (15, false),
    (16, true),
    (17, true),
    (18, false),
    (19, false),
    (20, false),
    (21, true),
    (22, true),
    (23, false),
    (24, true),
    (25, true),
    (26, false),
    (27, true),
    (28, false),
    (29, false),
    (30, false),
    (31, true),
    (32, false),
    (33, true),
    (34, true),
    (35, true),
    (36, false),
    (37, true),
    (38, true),
    (42, false),
    (43, false),
    (44, false),
    (45, false),
    (46, false),
    (47, false),
    (48, false),
    (49, false),
    (50, true),
    (51, true),
    (52, true),
    (53, false),
    (54, true),
    (55, true),
    (56, false),
    (57, false),
    (58, false),
    (59, false),
    (69, true),
    (70, true),
    (71, false),
    (72, true),
    (73, false),
    (74, false),
    (75, false),
    (76, false),
    (77, true),
    (78, true),
    (79, true),
    (80, true),
    (81, false),
    (99, true),
    (100, true),
    (101, true),
    (102, true),
    (103, true),
    (104, true),
    (105, true),
    (106, true),
    (107, false),
    (108, false),
    (109, false),
    (110, false),
    (111, false),
    (112, true),
    (113, true),
    (114, true),
    (115, true),
    (116, false),
    (117, false),
    (119, true),
    (120, true),
    (121, true),
    (122, true),
    (128, true),
    (138, true),
    (139, true),
    (1000, true),
    (1001, true),
    (1002, true),
    (1003, true),
    (1004, true),
    (2001, false),
    (2002, false),
];

/// A movie aborts the swing but not a cast; `ExStartScenePlayer` is skipped
/// while teleporting.
pub(super) fn admin_playmovie(world: &mut World, client_id: u32, args: &[&str]) {
    let movie = nth_arg::<i32>(args, 0).filter(|&id| MOVIES.iter().any(|&(mid, _)| mid == id));
    let Some(movie_id) = movie else {
        send_message(world, client_id, "Usage: //playmovie <id>");
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    play_movie(world, object_id, movie_id);
}

pub(crate) fn play_movie(world: &mut World, object_id: i32, movie_id: i32) {
    play_movie_group(world, &[object_id], movie_id);
}

/// A viewer already in a movie keeps that one but still counts toward the Esc
/// vote; half the viewers end it for all.
pub(crate) fn play_movie_group(world: &mut World, players: &[i32], movie_id: i32) {
    use data::model::components::space::InMovie;

    let escapable = MOVIES
        .iter()
        .find(|&&(mid, _)| mid == movie_id)
        .is_some_and(|&(_, escapable)| escapable);
    let viewers = players.to_vec();
    for &object_id in players {
        let Some(client_id) = world.clients.client_of_player(object_id) else {
            continue;
        };
        if world.objects.has_component::<InMovie>(&object_id) {
            continue;
        }
        crate::game_loop::combat::abort_attack(world, object_id);
        crate::game_loop::space::position::requests::handle_request_stop_move(world, client_id);
        world.objects.add_components(
            &object_id,
            InMovie {
                movie_id,
                escapable,
                viewers: viewers.clone(),
                votes: Vec::new(),
            },
        );
        let teleporting = world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.teleporting);
        if !teleporting {
            send_to_client(
                world,
                client_id,
                network::enter_world::ex_start_scene_player(movie_id),
            );
        }
    }
}

pub(crate) fn handle_end_scene_player(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some((object_id, movie_id)) =
        crate::game_loop::helpers::player_and_fields::<i32>(world, client_id, ex_body)
    else {
        return;
    };
    let matches = world
        .objects
        .get_component::<data::model::components::space::InMovie>(&object_id)
        .is_some_and(|m| movie_id != 0 && m.movie_id == movie_id);
    if matches {
        stop_movie(world, client_id, object_id);
    }
}

/// Only viewers still in this movie are stopped.
pub(crate) fn handle_escape_scene(world: &mut World, client_id: u32) {
    use data::model::components::space::InMovie;

    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let Some(movie) = world.objects.get_component::<InMovie>(&object_id) else {
        return;
    };
    if movie.votes.contains(&object_id) || !movie.viewers.contains(&object_id) || !movie.escapable {
        return;
    }
    let (movie_id, viewers) = (movie.movie_id, movie.viewers.clone());
    let same_holder = |m: &InMovie| m.movie_id == movie_id && m.viewers == viewers;
    let mut votes = 0;
    for viewer in &viewers {
        if let Some(m) = world.objects.get_component_mut::<InMovie>(viewer)
            && same_holder(m)
        {
            m.votes.push(object_id);
            votes = m.votes.len();
        }
    }
    if votes * 100 / viewers.len() < 50 {
        return;
    }
    for &viewer in &viewers {
        let watching = world
            .objects
            .get_component::<InMovie>(&viewer)
            .is_some_and(same_holder);
        if watching && let Some(viewer_client) = world.clients.client_of_player(viewer) {
            stop_movie(world, viewer_client, viewer);
        }
    }
}

fn stop_movie(world: &mut World, client_id: u32, object_id: i32) {
    let movie_id = world
        .objects
        .get_component::<data::model::components::space::InMovie>(&object_id)
        .map(|m| m.movie_id);
    let Some(movie_id) = movie_id else {
        return;
    };
    send_to_client(
        world,
        client_id,
        network::enter_world::ex_stop_scene_player(movie_id),
    );
    world
        .objects
        .remove_component::<data::model::components::space::InMovie>(&object_id);
}

pub(super) fn admin_event_trigger(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let (Some(id), Some(enabled)) = (
        nth_arg::<i32>(args, 0),
        args.get(1).map(|v| v.eq_ignore_ascii_case("true")),
    ) else {
        send_message(world, client_id, "Usage: //event_trigger id [true | false]");
        return;
    };
    let pkt = network::enter_world::event_trigger(id, enabled);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

pub(super) fn admin_set_displayeffect(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = target::current_npc(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(state) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, "Usage: //set_displayeffect <id>");
        return;
    };
    set_display_effect(world, target, state);
}

pub(crate) fn set_display_effect(world: &mut World, npc_oid: i32, state: i32) {
    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        n.display_effect = state;
    }
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, npc_oid) else {
        return;
    };
    let instance = crate::game_loop::helpers::instance_of(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &network::enter_world::ex_change_npc_state(npc_oid, state),
    );
}

pub(super) fn admin_camera(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    let Some(target) = target::current(world, object_id).filter(|&t| is_creature(world, t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return;
    };
    let (count, usage) = match command {
        "admin_cam" => (
            10,
            "Usage: //cam force angle1 angle2 time range duration relYaw relPitch isWide relAngle",
        ),
        "admin_camex" => (
            9,
            "Usage: //camex force angle1 angle2 time duration relYaw relPitch isWide relAngle",
        ),
        _ => (
            11,
            "Usage: //cam3 force angle1 angle2 time range duration relYaw relPitch isWide relAngle unk",
        ),
    };
    let values: Vec<i32> = args.iter().filter_map(|a| a.parse().ok()).collect();
    if args.len() != count || values.len() != count {
        send_message(world, client_id, usage);
        return;
    }
    let v = |i: usize| values[i];
    let packet = match command {
        "admin_cam" => server_packets::special_camera(
            target,
            v(0),
            v(1),
            v(2),
            v(3),
            v(5),
            v(4),
            v(6),
            v(7),
            v(8),
            v(9),
            0,
        ),
        // The `camex` form moves the duration into the range slot and writes
        // duration 0.
        "admin_camex" => server_packets::special_camera(
            target,
            v(0),
            v(1),
            v(2),
            v(3),
            v(4),
            0,
            v(5),
            v(6),
            v(7),
            v(8),
            0,
        ),
        _ => server_packets::special_camera(
            target,
            v(0),
            v(1),
            v(2),
            v(3),
            v(4),
            v(5),
            v(6),
            v(7),
            v(8),
            v(9),
            v(10),
        ),
    };
    send_to_client(world, client_id, packet);
}
