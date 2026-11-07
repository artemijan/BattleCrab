//! `AdminEffects`: invisibility, earthquake, atmosphere, sounds, paralysis,
//! big head, teams, social actions, abnormal visual effects, skill
//! animations, NPC display state, movies, event triggers and the targetable
//! toggle — all 36 commands through [`admin_effects`], which keeps Java's
//! `startsWith` chain and its `menu` tail.
//!
//! Kept quirks: the overlapping prefixes (see [`admin_effects`]); `//para` and
//! `//bighead` with nothing targeted do nothing; `//setteam` on a non-creature
//! skips the menu tail; the `//ave_abnormal` pager never shows the last page;
//! unknown abnormal names, bad social numbers and an unknown sky state do
//! nothing.
//!
//! Gaps: the abnormal visuals toggled here live in the admin list
//! (`AdminVisuals`), so an effect a buff draws is not stopped by a toggle;
//! `//para` blocks through `AdminFlags.paralyzed` (Java's `startParalyze`
//! also aborts the target's action).

use crate::game_loop::admin::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::object_name;
use crate::game_loop::helpers::{
    send_message, send_sm_bare_to_client, send_sys_message, send_to_client,
};
use crate::game_loop::net::broadcast;
use crate::game_loop::npc;
use crate::game_loop::npc::is_creature;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::components::space::Position;
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;

/// Port of `AdminEffects.performSocial` — broadcast a `SocialAction` on
/// `target`, gated by the same action-id ranges (NPCs 1..=20, players 2..=18 or
/// the level-up gesture). Returns whether the gesture was performed;
/// `NOTHING_HAPPENED` is sent to the GM on the out-of-range rejections exactly
/// as Java does inside this method.
fn perform_social(world: &World, action: i32, target: i32, gm_client_id: u32) -> bool {
    if !is_creature(world, target) {
        return false;
    }
    let is_npc = world
        .objects
        .has_component::<crate::model::npc::Npc>(&target);
    // (Java also rejects `Chest` NPCs outright; no Chest type exists here.)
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

/// Every creature (player or NPC) within `radius` of `center`, excluding
/// `exclude` — Java `World.forEachVisibleObjectInRange(activeChar, …)`, which
/// omits the reference object itself.
fn creatures_in_range(world: &World, center: &Position, radius: i32, exclude: i32) -> Vec<i32> {
    let r = radius as f64;
    let mut out = Vec::new();
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs {
            let oid = s.player_object_id();
            if oid == exclude {
                continue;
            }
            if world
                .objects
                .get_component::<Position>(&oid)
                .is_some_and(|p| center.distance_2d(p) <= r)
            {
                out.push(oid);
            }
        }
    }
    let region = crate::world::region_of(center.x, center.y);
    for oid in world.npcs_visible_from(region) {
        if world
            .objects
            .get_component::<Position>(&oid)
            .is_some_and(|p| center.distance_2d(p) <= r)
        {
            out.push(oid);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// AdminEffects' G19 tail (PLAN: close the milestone's unblock list): teams,
// targetable, GM paralysis, big head, cinematics, event triggers, NPC display
// state. Java: handlers/admincommandhandlers/AdminEffects.java.
// ---------------------------------------------------------------------------

/// Pin/unpin one GM abnormal visual (the `//ave_abnormal` storage).
pub(crate) fn set_admin_visual(world: &mut World, target: i32, ave: i16, on: bool) {
    use crate::model::components::player::AdminVisuals;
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

/// Java's `Movie` enum as `(client_id, isEscapable)` rows — the ids
/// `Movie.findByClientId` accepts. An id not in this table is refused with
/// the usage line, matching Java's `AdminEffects` catch around the lookup.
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
    (1000, true),
    (1001, true),
    (1002, true),
    (1003, true),
    (1004, true),
    (2001, false),
    (2002, false),
];

/// `Player.playMovie(holder)` — what both `//playmovie` and a script's
/// `playMovie(player, movie)` reach. `movie_id` is a `Movie` client id.
pub(crate) fn play_movie(world: &mut World, object_id: i32, movie_id: i32) {
    use crate::model::components::space::InMovie;

    let escapable = MOVIES
        .iter()
        .find(|&&(mid, _)| mid == movie_id)
        .is_some_and(|&(_, escapable)| escapable);

    let Some(client_id) = world.clients.client_of_player(object_id) else {
        return;
    };
    // `if (_movieHolder != null) return;`
    if world.objects.has_component::<InMovie>(&object_id) {
        return;
    }
    crate::game_loop::combat::abort_attack(world, object_id);
    crate::game_loop::space::position::handle_request_stop_move(world, client_id);
    world.objects.add_components(
        &object_id,
        InMovie {
            movie_id,
            escapable,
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
            crate::network::enter_world::ex_start_scene_player(movie_id),
        );
    }
}

/// `EndScenePlayer` (ex 0x58) — the client's own notice that the cinematic
/// finished. Java: ignored unless the echoed id matches the running movie,
/// then `stopMovie()` — which also answers `ExStopScenePlayer`, harmless for
/// a scene the client already ended.
pub(crate) fn handle_end_scene_player(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = commons::network::PacketReader::new(ex_body);
    let Some(movie_id) = r.read_i32() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let matches = world
        .objects
        .get_component::<crate::model::components::space::InMovie>(&object_id)
        .is_some_and(|m| movie_id != 0 && m.movie_id == movie_id);
    if matches {
        stop_movie(world, client_id, object_id);
    }
}

/// `RequestExEscapeScene` (ex 0x90) — the player pressed Esc. Java routes
/// this through `MovieHolder.playerEscapeVote`: refused for a non-escapable
/// movie; with a single viewer (the only case on this dist — `//playmovie`
/// plays to the GM alone) the vote passes at once and the movie stops.
pub(crate) fn handle_escape_scene(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let escapable = world
        .objects
        .get_component::<crate::model::components::space::InMovie>(&object_id)
        .is_some_and(|m| m.escapable);
    if escapable {
        stop_movie(world, client_id, object_id);
    }
}

/// Java `Player.stopMovie` — send `ExStopScenePlayer` and clear the state.
fn stop_movie(world: &mut World, client_id: u32, object_id: i32) {
    let movie_id = world
        .objects
        .get_component::<crate::model::components::space::InMovie>(&object_id)
        .map(|m| m.movie_id);
    let Some(movie_id) = movie_id else {
        return;
    };
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_stop_scene_player(movie_id),
    );
    world
        .objects
        .remove_component::<crate::model::components::space::InMovie>(&object_id);
}

/// `Npc.setDisplayEffect(val)`: keep the state for later `NpcInfo`s and
/// broadcast `ExChangeNpcState` from the NPC.
pub(crate) fn set_display_effect(world: &mut World, npc_oid: i32, state: i32) {
    if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc_oid)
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
        &crate::network::enter_world::ex_change_npc_state(npc_oid, state),
    );
}

// ---------------------------------------------------------------------------
// The handler: Java's `startsWith` chain over the raw command.
// ---------------------------------------------------------------------------

/// `AdminEffects.onCommand`. The command is matched the way Java's `if` chain
/// matches it, in Java's order, so the prefixes overlap as they do there:
/// `//invis_menu x` is `//invis`, `//para_all_menu` is `//para` on the
/// target, `//unpara_all_menu` is `//unpara`, and `//earthquake_menu` and
/// `//effect_menu` are their bare forms. After the branch, a command
/// containing `menu` anywhere re-shows the effects panel (`social.htm` when
/// it also contains `social`); the branches that return early skip it, and
/// `//invis_menu` blanks its command so it shows `gm_menu.htm` instead.
pub(super) fn admin_effects(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split_whitespace();
    st.next();
    let tokens: Vec<&str> = st.collect();
    let mut command = full;
    if full == "admin_invis_menu" {
        let hidden = world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&object_id)
            .is_some_and(|f| f.hidden);
        super::flags::set_hidden(world, client_id, object_id, !hidden);
        command = "";
        super::menu::show_admin_html(world, client_id, "gm_menu.htm");
    } else if full.starts_with("admin_invis") {
        super::flags::set_hidden(world, client_id, object_id, true);
    } else if full.starts_with("admin_vis") {
        super::flags::set_hidden(world, client_id, object_id, false);
    } else if full.starts_with("admin_setinvis") {
        let Some(target) = target::current(world, object_id).filter(|&t| is_creature(world, t))
        else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        let invisible = !world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&target)
            .is_some_and(|f| f.hidden);
        crate::game_loop::space::visibility::set_invisible(world, target, invisible);
        let name = object_name(world, target);
        send_sys_message(
            world,
            client_id,
            &format!(
                "You've made {name} {}.",
                if invisible { "invisible" } else { "visible" }
            ),
        );
        if world.objects.has_component::<Player>(&target) {
            crate::game_loop::character::player_info::broadcast_user_info(world, target);
        }
    } else if full.starts_with("admin_earthquake") {
        match (int_token(&tokens, 0), int_token(&tokens, 1)) {
            (Some(intensity), Some(duration)) => {
                if let Some(pos) = maybe_position(world, object_id) {
                    let packet =
                        server_packets::earthquake(pos.x, pos.y, pos.z, intensity, duration);
                    broadcast::broadcast_including_self(world, object_id, &packet);
                }
            }
            _ => send_sys_message(
                world,
                client_id,
                "Usage: //earthquake <intensity> <duration>",
            ),
        }
    } else if full.starts_with("admin_atmosphere") {
        match (tokens.first(), tokens.get(1), int_token(&tokens, 2)) {
            (Some(&kind), Some(&state), Some(duration)) => {
                admin_atmosphere(world, client_id, kind, state, duration)
            }
            _ => send_sys_message(
                world,
                client_id,
                "Usage: //atmosphere <signsky dawn|dusk>|<sky day|night|red> <duration>",
            ),
        }
    } else if full == "admin_play_sounds" {
        super::menu::show_admin_html(world, client_id, "songs/songs.htm");
    } else if full.starts_with("admin_play_sounds") {
        match full.get(18..) {
            Some(page) => {
                super::menu::show_admin_html(world, client_id, &format!("songs/songs{page}.htm"))
            }
            None => send_sys_message(world, client_id, "Usage: //play_sounds <pagenumber>"),
        }
    } else if full.starts_with("admin_play_sound") {
        match full.get(17..) {
            Some(sound) => {
                // `new PlaySound(1, sound, 0, 0, 0, 0, 0)` to the GM and to
                // everyone who sees them.
                let packet = server_packets::play_music(sound);
                broadcast::broadcast_including_self(world, object_id, &packet);
                send_sys_message(world, client_id, &format!("Playing {sound}."));
            }
            None => send_sys_message(world, client_id, "Usage: //play_sound <soundname>"),
        }
    } else if full == "admin_para_all" {
        for player in visible_players(world, object_id) {
            if !crate::game_loop::helpers::is_gm(world, player) {
                set_paralysis(world, player, "PARALYZE", true);
            }
        }
    } else if full == "admin_unpara_all" {
        for player in visible_players(world, object_id) {
            set_paralysis(world, player, "PARALYZE", false);
        }
    } else if full.starts_with("admin_para") || full.starts_with("admin_unpara") {
        let on = full.starts_with("admin_para");
        let ave = if tokens.first().copied().unwrap_or("1") == "1" {
            "PARALYZE"
        } else {
            "FLESH_STONE"
        };
        // A null target throws inside Java's `try`: nothing happens.
        if let Some(target) = target::current(world, object_id).filter(|&t| is_creature(world, t)) {
            set_paralysis(world, target, ave, on);
        }
    } else if full.starts_with("admin_bighead") || full.starts_with("admin_shrinkhead") {
        if let Some(target) = target::current(world, object_id).filter(|&t| is_creature(world, t)) {
            let ave = crate::model::skill::abnormal::abnormal_visual_client_id("BIG_HEAD")
                .expect("known AVE");
            set_admin_visual(world, target, ave, full.starts_with("admin_bighead"));
            refresh_visuals(world, target);
        }
    } else if full == "admin_clearteams" {
        for player in visible_players(world, object_id) {
            set_team(world, player, 0);
        }
    } else if full.starts_with("admin_setteam_close") {
        let radius = match tokens.get(1) {
            Some(r) => r.parse::<i32>().ok(),
            None => Some(400),
        };
        match (tokens.first().and_then(|t| team_value(t)), radius) {
            (Some(team), Some(radius)) => {
                for player in
                    crate::game_loop::helpers::visible_players_in_range(world, object_id, radius)
                {
                    set_team(world, player, team);
                }
            }
            _ => send_sys_message(
                world,
                client_id,
                "Usage: //setteam_close <none|blue|red> [radius]",
            ),
        }
    } else if full.starts_with("admin_setteam") {
        let team = tokens.first().and_then(|t| team_value(t));
        let target = target::current(world, object_id);
        match (team, target) {
            (Some(team), Some(target)) => {
                if !is_creature(world, target) {
                    return;
                }
                set_team(world, target, team);
            }
            _ => send_sys_message(world, client_id, "Usage: //setteam <none|blue|red>"),
        }
    } else if full.starts_with("admin_social") {
        admin_social(world, client_id, object_id, full, &tokens);
    } else if full.starts_with("admin_ave_abnormal") {
        if !admin_ave_abnormal(world, client_id, object_id, full, &tokens) {
            return;
        }
    } else if full.starts_with("admin_effect") || full.starts_with("admin_npc_use_skill") {
        admin_effect(world, client_id, object_id, &tokens);
    } else if full.starts_with("admin_set_displayeffect") {
        let Some(target) = target::current(world, object_id)
            .filter(|t| world.objects.has_component::<crate::model::npc::Npc>(t))
        else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        match int_token(&tokens, 0) {
            Some(state) => set_display_effect(world, target, state),
            None => send_sys_message(world, client_id, "Usage: //set_displayeffect <id>"),
        }
    } else if full.starts_with("admin_playmovie") {
        match int_token(&tokens, 0).filter(|&id| MOVIES.iter().any(|&(mid, _)| mid == id)) {
            Some(movie_id) => play_movie(world, object_id, movie_id),
            None => send_sys_message(world, client_id, "Usage: //playmovie <id>"),
        }
    } else if full.starts_with("admin_event_trigger") {
        // `Boolean.parseBoolean(st.nextToken())`: the token must be there,
        // and anything but `true` (any case) is false.
        match (int_token(&tokens, 0), tokens.get(1)) {
            (Some(id), Some(flag)) => {
                let packet = crate::network::enter_world::event_trigger(
                    id,
                    flag.eq_ignore_ascii_case("true"),
                );
                broadcast::broadcast_including_self(world, object_id, &packet);
            }
            _ => send_sys_message(world, client_id, "Usage: //event_trigger id [true | false]"),
        }
    } else if full.starts_with("admin_settargetable") {
        crate::game_loop::helpers::update_admin_flags(world, object_id, |f| {
            f.untargetable = !f.untargetable
        });
    }
    if command.contains("menu") {
        let file = if command.contains("social") {
            "social.htm"
        } else {
            "effects_menu.htm"
        };
        super::menu::show_admin_html(world, client_id, file);
    }
}

/// `Integer.parseInt(st.nextToken())` at token `i`.
fn int_token(tokens: &[&str], i: usize) -> Option<i32> {
    tokens.get(i).and_then(|t| t.parse().ok())
}

/// `Team.valueOf(token.toUpperCase())`.
fn team_value(token: &str) -> Option<u8> {
    match token.to_uppercase().as_str() {
        "NONE" => Some(0),
        "BLUE" => Some(1),
        "RED" => Some(2),
        _ => None,
    }
}

/// `World.forEachVisibleObject(gm, Player.class, …)`: every player the GM's
/// region can see, the GM excluded.
fn visible_players(world: &World, object_id: i32) -> Vec<i32> {
    crate::game_loop::helpers::visible_players_in_range(world, object_id, i32::MAX)
}

/// `Creature.setTeam`: a player re-broadcasts its user info (`Player.setTeam`)
/// and an NPC its `NpcInfo` (`Npc.setTeam`).
fn set_team(world: &mut World, target: i32, team: u8) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.team = team;
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    } else if let Some(n) = world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&target)
    {
        n.team = team;
        npc::introduce_npc(world, target);
    }
}

/// `startAbnormalVisualEffect` / `stopAbnormalVisualEffect` +
/// `setBlockActions` (+ `startParalyze` on the way in) + `broadcastInfo`.
fn set_paralysis(world: &mut World, target: i32, ave: &str, on: bool) {
    let ave = crate::model::skill::abnormal::abnormal_visual_client_id(ave).expect("known AVE");
    crate::game_loop::helpers::update_admin_flags(world, target, |f| f.paralyzed = on);
    set_admin_visual(world, target, ave, on);
    refresh_visuals(world, target);
}

/// `Creature.updateAbnormalVisualEffects` / `broadcastInfo`: a player's own
/// client gets its abnormal-visual packet with the user info, an NPC is
/// re-described.
fn refresh_visuals(world: &mut World, target: i32) {
    if world.objects.has_component::<Player>(&target) {
        super::flags::push_admin_visuals(world, target);
    } else if world
        .objects
        .has_component::<crate::model::npc::Npc>(&target)
    {
        npc::broadcast_npc_info(world, target);
    }
}

/// `adminAtmosphere`: `sky night|day|red` broadcast to everyone online; any
/// other type is the usage line, and an unknown sky state does nothing.
fn admin_atmosphere(world: &mut World, client_id: u32, kind: &str, state: &str, duration: i32) {
    if kind != "sky" {
        send_sys_message(
            world,
            client_id,
            "Usage: //atmosphere <signsky dawn|dusk>|<sky day|night|red> <duration>",
        );
        return;
    }
    let packet = match state {
        "night" => server_packets::sun_set(),
        "day" => server_packets::sun_rise(),
        "red" => server_packets::ex_red_sky(if duration != 0 { duration } else { 10 }),
        _ => return,
    };
    world.broadcast_to_all_online(&packet);
}

/// `//social <id> [player_name|radius]`. Two tokens: a named player, else a
/// radius over everything the GM sees. One token: the target, or the GM. Any
/// other count is the usage line unless the command contains `menu`. A bad
/// number throws into Java's empty `catch`: nothing.
fn admin_social(world: &mut World, client_id: u32, object_id: i32, full: &str, tokens: &[&str]) {
    match tokens.len() {
        2 => {
            let Ok(social) = tokens[0].parse::<i32>() else {
                return;
            };
            if let Some(pid) = find_online_player(world, tokens[1]) {
                if perform_social(world, social, pid, client_id) {
                    let name = object_name(world, pid);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} was affected by your request."),
                    );
                }
            } else if let Ok(radius) = tokens[1].parse::<i32>() {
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
                send_sys_message(world, client_id, "Incorrect parameter");
            }
        }
        1 => {
            let Ok(social) = tokens[0].parse::<i32>() else {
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
        _ if !full.contains("menu") => send_sys_message(
            world,
            client_id,
            "Usage: //social <social_id> [player_name|radius]",
        ),
        _ => {}
    }
}

/// `//effect` / `//npc_use_skill <skill> [level [hittime]]`: the target, or
/// the GM, plays the skill's `MagicSkillUse` toward the GM. Any unparsable
/// number is the usage line.
fn admin_effect(world: &mut World, client_id: u32, object_id: i32, tokens: &[&str]) {
    let usage = "Usage: //effect skill [level | level hittime]";
    let parsed = (|| {
        let skill = tokens.first()?.parse::<i32>().ok()?;
        let level = match tokens.get(1) {
            Some(t) => t.parse::<i32>().ok()?,
            None => 1,
        };
        let hit_time = match tokens.get(2) {
            Some(t) => t.parse::<i32>().ok()?,
            None => 1,
        };
        Some((skill, level, hit_time))
    })();
    let Some((skill_id, level, hit_time)) = parsed else {
        send_sys_message(world, client_id, usage);
        return;
    };
    let source = target::current(world, object_id).unwrap_or(object_id);
    if !is_creature(world, source) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    let (Some(src_pos), Some(gm_pos)) = (
        maybe_position(world, source),
        maybe_position(world, object_id),
    ) else {
        return;
    };
    let packet = server_packets::magic_skill_use_raw(
        (source, src_pos.x, src_pos.y, src_pos.z),
        (object_id, gm_pos.x, gm_pos.y, gm_pos.z),
        skill_id,
        level,
        hit_time,
    );
    broadcast::broadcast_including_self(world, source, &packet);
    let name = object_name(world, source);
    send_message(
        world,
        client_id,
        &format!("{name} performs MSU {skill_id}/{level} by your request."),
    );
}

/// Entries per page of the effect list (`PageBuilder.newBuilder(…, 100, …)`).
const AVE_PAGE_SIZE: usize = 100;

/// `//ave_abnormal [page | NAME [radius]]`. A name (an exact
/// `AbnormalVisualEffect.valueOf`, unknown → nothing) toggles the effect on
/// every creature the GM sees within `radius` when one is given, else on the
/// target or the GM; no name or a number opens the paged list. Returns
/// `false` where Java's handler returns before its `menu` tail.
fn admin_ave_abnormal(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    tokens: &[&str],
) -> bool {
    let param1 = tokens.first().copied();
    let Some(name) = param1.filter(|p| !commons::util::is_numeric(p)) else {
        let page = match param1 {
            Some(p) => p.parse::<i32>().unwrap_or_else(|_| {
                send_sys_message(world, client_id, "Incorrect page.");
                0
            }),
            None => 0,
        };
        show_ave_menu(world, client_id, page);
        send_sys_message(
            world,
            client_id,
            &format!(
                "Usage: //{} <AbnormalVisualEffect> [radius]",
                full.replace("admin_", "")
            ),
        );
        return false;
    };
    let Some(ave) = crate::model::skill::abnormal::abnormal_visual_client_id(name) else {
        return false;
    };
    let param2 = (tokens.len() == 2).then(|| tokens[1]);
    let radius = param2
        .filter(|p| commons::util::is_numeric(p))
        .and_then(|p| p.parse::<i32>().ok())
        .unwrap_or(0);
    if radius > 0 {
        if let Some(center) = maybe_position(world, object_id) {
            for oid in creatures_in_range(world, &center, radius, object_id) {
                toggle_ave(world, oid, ave);
            }
        }
        send_sys_message(
            world,
            client_id,
            &format!(
                "Affected all characters in radius {} by {name} abnormal visual effect.",
                param2.unwrap_or_default()
            ),
        );
    } else {
        let obj = target::current(world, object_id).unwrap_or(object_id);
        if is_creature(world, obj) {
            toggle_ave(world, obj, ave);
            let target_name = object_name(world, obj);
            send_message(
                world,
                client_id,
                &format!("{target_name} affected by {name} abnormal visual effect."),
            );
        } else {
            send_sm_bare_to_client(world, client_id, sm_ids::NOTHING_HAPPENED);
        }
    }
    true
}

/// `performAbnormalVisualEffect`: start the effect when absent, stop it when
/// present.
fn toggle_ave(world: &mut World, target: i32, ave: i16) {
    let on = !world
        .objects
        .get_component::<crate::model::components::player::AdminVisuals>(&target)
        .is_some_and(|v| v.0.contains(&ave));
    set_admin_visual(world, target, ave, on);
    refresh_visuals(world, target);
}

/// The `//ave_abnormal` list: `ave_abnormal.htm` with a button per
/// `AbnormalVisualEffect`, paged by `PageBuilder` in `ButtonsStyle`.
///
/// Ported as Java builds it: the pager is drawn before the page is clamped
/// and is handed `pages - 1`, so the last page never gets a button, and the
/// clamp tests `>` (a typed page equal to the count lists nothing).
fn show_ave_menu(world: &World, client_id: u32, page: i32) {
    let all = crate::model::skill::abnormal::ABNORMAL_VISUAL_EFFECTS;
    let pages = all.len().div_ceil(AVE_PAGE_SIZE) as i32;
    let pager = if pages > 1 {
        buttons_pager("bypass -h admin_ave_abnormal", page, pages - 1)
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (AVE_PAGE_SIZE as i32 * current).max(0) as usize;
    let mut body = String::new();
    for (name, id) in all.iter().skip(start).take(AVE_PAGE_SIZE) {
        body.push_str(&format!(
            "<button action=\"bypass admin_ave_abnormal {name}\" align=left icon=teleport>\
             {name}({id})</button>"
        ));
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "ave_abnormal.htm",
        &[("pages", pages_html), ("abnormals", body)],
    );
}

/// `DefaultPageHandler.apply` in `ButtonsStyle` (40×15 buttons, the current
/// page as plain text, two pages either side and the two at each end).
fn buttons_pager(bypass: &str, current: i32, pages: i32) -> String {
    const OFFSET: i32 = 2;
    const SEP: &str = "<td align=center> | </td>";
    let entry = |i: i32| {
        if current == i {
            format!("<td>{}</td>", i + 1)
        } else {
            format!(
                "<td><button action=\"{bypass} {i}\" value=\"{}\" width=\"40\" height=\"15\" \
                 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>",
                i + 1
            )
        }
    };
    let start = (current - OFFSET).max(0);
    let finish = (current + OFFSET + 1).min(pages);
    let mut sb = String::new();
    if start > OFFSET {
        for i in 0..OFFSET {
            sb.push_str(&entry(i));
        }
        sb.push_str(SEP);
    }
    for i in start..finish {
        sb.push_str(&entry(i));
    }
    if pages > finish {
        sb.push_str(SEP);
        for i in pages - OFFSET..pages {
            sb.push_str(&entry(i));
        }
    }
    sb
}
