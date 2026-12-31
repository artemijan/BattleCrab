//! Movement commands — `AdminGmSpeed`/`AdminSuperHaste` and the `AdminTeleport`
//! family (`//teleport`, `//recall`, `//teleto`, the directional `//go*`,
//! `//sendhome`, `//walk`, `//teleport_character`, `//recall_npc`, and the
//! teleport HTML menus).

use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{instance_of, nth_arg, send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::npc;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::instances;
use crate::game_loop::space::position;
use crate::game_loop::space::position::reported::in_world;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::AdminTeleportType;
use data::model::Player;
use data::model::components::stats::Speeds;
use data::model::npc::Npc;
use network::server_packets::sm_ids;

/// `AdminGmSpeed` — scale the target player's (or self's) movement speed. Java
/// **The argument is an outright multiplier, not a boost**, despite Java naming
/// it `runSpeedBoost`. It goes in through `addFixedValue`, and a fixed value is
/// an *override*: `CreatureStat.getValue` returns it directly and never reaches
/// the finalizer. So `//gmspeed 3` is the template base × 3 (buffs and the
/// speed cap ignored), and `//gmspeed 1` is the bare template speed rather
/// than double speed. This read `1 + boost` — off by one whole multiple
/// of base speed at every setting except 0.
///
/// `0` removes the fixed value, i.e. back to the normally-finalized speed.
/// Range 0..=10 is Java's own custom clamp ("real retail limit is unknown").
///
/// The target is any **Creature** — Java takes `target.isCreature()`, so an NPC
/// can be sped up too; only a non-creature target falls back to the GM.
pub(super) fn admin_gmspeed(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    // `Config.USE_SUPER_HASTE_AS_GM_SPEED` (**False** here) — Java's
    // "rollback feature for old custom way, in order to make everyone happy":
    // the whole command forwards to `//superhaste <token>` and returns, so the
    // 0..=10 clamp below never runs and the argument is read as a super-haste
    // level instead of a speed multiplier.
    if world.cfg.general.use_super_haste_as_gm_speed {
        admin_superhaste(world, client_id, object_id, args);
        return;
    }
    let Some(mult) = nth_arg::<f64>(args, 0).filter(|b| (0.0..=10.0).contains(b)) else {
        send_message(world, client_id, "//gmspeed [0...10]");
        return;
    };
    // Java's `getTarget()` filtered by `isCreature()`; the port's creature
    // targets are players and NPCs.
    let target = target::current(world, object_id)
        .filter(|oid| {
            world.objects.has_component::<Player>(oid) || world.objects.has_component::<Npc>(oid)
        })
        .unwrap_or(object_id);
    if world.objects.has_component::<Player>(&target) {
        // `removeFixedValue` on every speed stat, then on a non-zero
        // multiplier `addFixedValue(stat, template base × mult)`: the
        // template's own base speeds, buffs and the speed cap bypassed.
        use data::model::stats::Stat;
        let bases = world.objects.get_component::<Speeds>(&target).map(|s| {
            [
                (Stat::RunSpeed, s.base_run_spd),
                (Stat::WalkSpeed, s.base_walk_spd),
                (Stat::SwimRunSpeed, s.base_swim_run_spd),
                (Stat::SwimWalkSpeed, s.base_swim_walk_spd),
            ]
        });
        if let (Some(bases), Some(mods)) = (
            bases,
            world
                .objects
                .get_component_mut::<data::model::components::stats::StatModifiers>(&target),
        ) {
            for (stat, base) in bases {
                mods.fixed.remove(&stat);
                if mult > 0.0 {
                    mods.fixed.insert(stat, base * mult);
                }
            }
        }
        crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    } else {
        // The same fixed values on an NPC: its modifiers are rebuilt from
        // template and buffs, so the multiplier is kept on the NPC and every
        // recompute fixes the speeds at template base × it.
        use data::model::components::stats::GmSpeedFixed;
        if mult > 0.0 {
            world.objects.add_components(&target, GmSpeedFixed(mult));
        } else {
            world.objects.remove_component::<GmSpeedFixed>(&target);
        }
        crate::game_loop::servitor::recalculate_summon_stats(world, target);
    }
    let name = if let Some(p) = world.objects.get_component::<Player>(&target) {
        p.name.clone()
    } else {
        world
            .objects
            .get_component::<Npc>(&target)
            .and_then(|n| n.template(&world.data).map(|t| t.name.clone()))
            .unwrap_or_default()
    };
    if world.objects.has_component::<Player>(&target) {
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    } else if let Some(pkt) = crate::game_loop::space::visibility::npc_info_bytes(world, target) {
        // Java `broadcastInfo()` for a non-player creature.
        broadcast::broadcast_including_self(world, target, &pkt);
    }
    send_message(
        world,
        client_id,
        // Java concatenates the double (`200.0`) and a literal "0".
        &format!("[{name}] speed is [{:?}0]% fast.", mult * 100.0),
    );
}

/// `AdminTeleport`'s `//move_to <x> <y> <z>` (the main-menu "Teleport" button,
/// `admin_move_to $qbox`) — a faithful port of `AdminTeleport`'s `admin_move_to`
/// + `teleportTo`. Empty coordinates (blank `QuickBox`) open `teleports.htm`
///   (Java's `StringIndexOutOfBoundsException` branch); a non-numeric token sends
///   the usage line and opens `teleports.htm` (`NumberFormatException`); too few
///   tokens sends "Wrong or no Coordinates given." (`teleportTo`'s
///   `NoSuchElementException`); valid coordinates teleport the GM and confirm.
pub(super) fn admin_move_to(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        super::menu::show_admin_html(world, client_id, "teleports.htm");
        return;
    }
    // Emulate `teleportTo`'s sequential tokenizer parse of exactly three ints.
    let mut coords = [0i32; 3];
    for (i, slot) in coords.iter_mut().enumerate() {
        match args.get(i) {
            // Fewer than three tokens → `NoSuchElementException`.
            None => {
                send_message(world, client_id, "Wrong or no Coordinates given.");
                return;
            }
            // Non-numeric token → `NumberFormatException` (outer catch).
            Some(tok) => {
                if let Ok(v) = tok.parse::<i32>() {
                    *slot = v;
                } else {
                    refuse_move_to(world, client_id);
                    return;
                }
            }
        }
    }
    let [x, y, z] = coords;
    if !in_world((x, y, z)) {
        refuse_move_to(world, client_id);
        return;
    }
    instances::teleport_out(world, object_id, x, y, z);
    send_message(
        world,
        client_id,
        &format!("You have been teleported to {}", args.join(" ")),
    );
}

/// `//move_to` with coordinates that name no point of the map.
fn refuse_move_to(world: &World, client_id: u32) {
    send_message(world, client_id, "Usage: //move_to <x> <y> <z>");
    super::menu::show_admin_html(world, client_id, "teleports.htm");
}

/// `AdminTeleport`'s coordinate form (`//teleport <x> <y> [z]`) — send the GM
/// to an explicit location in their own instance. Java reads each number as a
/// float and truncates it; a missing `z` is the geodata height under the
/// point (`getHeight(x, y, 10000)`). Anything unreadable is "Wrong
/// coordinates!".
///
/// The sibling variants live next door: [`admin_teleportto`] takes a player
/// name, [`admin_teleport_to_character`] uses the current target, and
/// [`admin_move_to`] is the html picker's button.
pub(super) fn admin_teleport_coords(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    // `(int) Float.parseFloat(token)`: a cast that saturates, NaN to 0.
    let float = |i: usize| {
        args.get(i)
            .and_then(|t| t.parse::<f32>().ok())
            .map(ToNumber::to_i32)
    };
    // Off the map is no better than unreadable: Java would send the GM there.
    let spot = float(0)
        .zip(float(1))
        .filter(|&(x, y)| in_world((x, y, 0)))
        .and_then(|(x, y)| {
            let z = match args.get(2) {
                None => world.geo_of(object_id).get_height(x, y, 10000),
                Some(_) => float(2)?,
            };
            Some((x, y, z))
        })
        .filter(|&at| in_world(at));
    let Some((x, y, z)) = spot else {
        send_message(world, client_id, "Wrong coordinates!");
        return;
    };
    super::death::teleport_player(world, object_id, x, y, z);
}

/// `teleToLocation(loc, randomOffset, instance)`: into `instance` (0 is the
/// overworld), leaving the instance the subject stood in when it differs.
fn tele_into(
    world: &mut World,
    subject: i32,
    instance: i32,
    (x, y, z): (i32, i32, i32),
    scattered: bool,
) {
    if instance_of(world, subject) != instance {
        instances::leave(world, subject);
        if instance != 0 {
            let back = position::pos_of(world, subject).unwrap_or((x, y, z));
            world.instances.add_member(instance, subject, back);
            world.objects.add_components(
                &subject,
                data::model::components::space::InstanceId(instance),
            );
        }
    }
    if scattered {
        super::death::teleport_player_scattered(world, subject, x, y, z);
    } else {
        super::death::teleport_player(world, subject, x, y, z);
    }
}

/// `AdminTeleport.teleportCharacter(player, loc, activeChar)`: a jailed player
/// stays put ("Sorry, player NAME is in Jail."); anyone else is told "Admin is
/// teleporting you." and lands scattered at `loc` in the GM's instance, the
/// GM told "You have recalled NAME".
fn recall_to(world: &mut World, client_id: u32, gm: i32, player: i32, loc: (i32, i32, i32)) {
    let name = player_name_or_empty(world, player);
    if world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.jailed)
    {
        send_message(
            world,
            client_id,
            &format!("Sorry, player {name} is in Jail."),
        );
        return;
    }
    send_message(world, client_id, &format!("You have recalled {name}"));
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player) {
        send_message(world, cid, "Admin is teleporting you.");
    }
    let instance = instance_of(world, gm);
    tele_into(world, player, instance, loc, true);
}

/// `AdminTeleport`'s `//recall <name>` — exactly one name (else "Usage:
/// //recall <playername>"; a bare `//recall` misses Java's `"admin_recall "`
/// guard and does nothing). An online player comes to the GM
/// ([`recall_to`]); an offline one has their stored position set to the GM's
/// (Java `changeCharacterPosition`, answered by
/// [`on_offline_character_moved`]).
pub(super) fn admin_recall(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        return;
    }
    let [name] = args else {
        send_message(world, client_id, "Usage: //recall <playername>");
        return;
    };
    let Some(gm_pos) = position::pos_of(world, object_id) else {
        return;
    };
    match find_online_player(world, name) {
        Some(player) => recall_to(world, client_id, object_id, player, gm_pos),
        None => {
            let _ = world.db.send(db::DbCommand::MoveOfflineCharacter {
                client_id,
                char_name: (*name).to_string(),
                x: gm_pos.0,
                y: gm_pos.1,
                z: gm_pos.2,
            });
        }
    }
}

/// The DB's answer to an offline `//recall`: Java's two lines.
pub(crate) fn on_offline_character_moved(
    world: &mut World,
    client_id: u32,
    name: &str,
    (x, y, z): (i32, i32, i32),
    moved: bool,
) {
    let text = if moved {
        format!("Player's [{name}] position is now set to ({x},{y},{z}).")
    } else {
        "Character not found or position unaltered.".to_string()
    };
    send_message(world, client_id, &text);
}

/// `AdminTeleport.teleportToCharacter`: a missing or non-player target answers
/// `INVALID_TARGET`, the GM themself `YOU_CANNOT_USE_THIS_ON_YOURSELF`; a
/// successful jump lands scattered beside the player in their instance and
/// confirms by name.
fn teleport_to_character(world: &mut World, client_id: u32, gm: i32, target: Option<i32>) {
    let Some(target) = target.filter(|t| world.objects.has_component::<Player>(t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if target == gm {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
        return;
    }
    let Some(loc) = position::pos_of(world, target) else {
        return;
    };
    let instance = instance_of(world, target);
    tele_into(world, gm, instance, loc, true);
    let name = player_name_or_empty(world, target);
    send_message(
        world,
        client_id,
        &format!("You have teleported to character {name}."),
    );
}

/// `AdminTeleport`'s `//teleport_to_character` — go to the targeted player.
pub(super) fn admin_teleport_to_character(world: &mut World, client_id: u32, object_id: i32) {
    let target = target::current(world, object_id);
    teleport_to_character(world, client_id, object_id, target);
}

/// `AdminTeleport`'s `//teleportto <name>` — go to a **named** player.
///
/// Java's guard is `startsWith("admin_teleportto ")` — *with* the trailing
/// space — so a bare `//teleportto` misses it and falls through the if-chain
/// into the next arm, `startsWith("admin_teleport")`, whose tokenizer then
/// fails on the missing coordinates. Following the fallthrough rather than
/// returning quietly keeps that "Wrong coordinates!" reply.
pub(super) fn admin_teleportto(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let name = args.join(" ");
    if name.trim().is_empty() {
        admin_teleport_coords(world, client_id, object_id, args);
        return;
    }
    let target = find_online_player(world, name.trim());
    teleport_to_character(world, client_id, object_id, target);
}

/// `AdminTeleport`'s click-to-move latches — the "Move:" row of
/// `html/admin/move.htm` ("Additional Movement Options"). Java arms
/// `Player.setTeleMode(...)` and the next `MoveToLocation` consumes it
/// (see [`position::requests::handle_move_to_location`]):
///
/// * `//instant_move` → `DEMONIC` ("Demonic mode")
/// * `//teleto sayune` → `SAYUNE`
/// * `//teleto charge` → `CHARGE`
/// * `//teleto end` → `NORMAL` ("Normal mode"), the only one with no chat line
///
/// The confirmation strings are Java's verbatim (`BuilderUtil.sendSysMessage`).
pub(super) fn admin_teleto_mode(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    mode: AdminTeleportType,
) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.tele_mode = mode;
    } else {
        return;
    }
    let msg = match mode {
        AdminTeleportType::Demonic => "Instant move ready. Click where you want to go.",
        AdminTeleportType::Sayune => "Sayune move ready. Click where you want to go.",
        AdminTeleportType::Charge => "Charge move ready. Click where you want to go.",
        // Java's `admin_teleto end` arm only calls `setTeleMode(NORMAL)`;
        // `//teleto` never arms the zone-point mode.
        AdminTeleportType::Normal | AdminTeleportType::ZonePoint => return,
    };
    send_message(world, client_id, msg);
}

/// `AdminTeleport`'s directional `//gonorth|gosouth|goeast|gowest|goup|godown
/// [offset]` — nudge the GM by `offset` (default 150) units along one axis
/// (Java: north = -y, south = +y, east = +x, west = -x, up = +z, down = -z),
/// then re-open the `move.htm` nudge pad (`showTeleportWindow`) so the arrows
/// stay under the cursor for the next click. An offset that does not parse is
/// the usage line.
pub(super) fn admin_go(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    dir: &str,
    args: &[&str],
) {
    let offset = match args.first() {
        None => Some(150),
        Some(t) => t.parse::<i32>().ok(),
    };
    let usage = "Usage: //go<north|south|east|west|up|down> [offset] (default 150)";
    let Some(offset) = offset else {
        send_message(world, client_id, usage);
        return;
    };
    let Some(mut pos) = position::maybe_position(world, object_id) else {
        return;
    };
    match dir {
        "east" => pos.x = pos.x.saturating_add(offset),
        "west" => pos.x = pos.x.saturating_sub(offset),
        "north" => pos.y = pos.y.saturating_sub(offset),
        "south" => pos.y = pos.y.saturating_add(offset),
        "up" => pos.z = pos.z.saturating_add(offset),
        _ => pos.z = pos.z.saturating_sub(offset),
    }
    if !in_world((pos.x, pos.y, pos.z)) {
        send_message(world, client_id, usage);
        return;
    }
    super::death::teleport_player(world, object_id, pos.x, pos.y, pos.z);
    super::menu::show_admin_html(world, client_id, "move.htm");
}

/// The `<x> <y> <z>` a command opens with, when it is a point of the map.
fn coordinates(args: &[&str]) -> Option<(i32, i32, i32)> {
    Some((nth_arg(args, 0)?, nth_arg(args, 1)?, nth_arg(args, 2)?)).filter(|&at| in_world(at))
}

/// `AdminTeleport`'s `//walk <x> <y> <z>` — the "Walk" button next to "Tele" on
/// `move.htm`. Java sets `AI_INTENTION_MOVE_TO`, i.e. the GM *walks* there
/// under the ordinary movement pipeline (geodata clamp, pathfinder, arrival
/// events) rather than teleporting; the pair only makes sense as a pair, so
/// this routes to the same [`on_intention_move_to`](position::requests::on_intention_move_to)
/// the move packet uses (`setIntention(MOVE_TO)`: sitting or busy, the GM gets
/// `ActionFailed`). A malformed coordinate is swallowed silently, as in Java
/// (`catch (Exception e) {}` with an empty body).
pub(super) fn admin_walk(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(spot) = coordinates(args) else {
        return;
    };
    position::requests::on_intention_move_to(world, client_id, object_id, spot);
}

/// `AdminTeleport`'s `//sendhome [name]` (confirm dialog) — the named player
/// (`THAT_PLAYER_IS_NOT_ONLINE` when not), or the targeted one
/// (`INVALID_TARGET`), goes to their race's home town; two or more names is
/// the usage line.
pub(super) fn admin_sendhome(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let player = match args {
        [] => target::current_player(world, object_id).ok_or(sm_ids::INVALID_TARGET),
        [name] => find_online_player(world, name).ok_or(sm_ids::THAT_PLAYER_IS_NOT_ONLINE),
        _ => {
            send_message(world, client_id, "Usage: //sendhome <playername>");
            return;
        }
    };
    match player {
        Ok(player) => teleport_home(world, player),
        Err(sm) => send_sm_bare_to_client(world, client_id, sm),
    }
}

/// `AdminTeleport.teleportHome`: the race's town region
/// (`getSpawnLocByRegionName`), out of any instance and scattered. Humans and
/// the races with no town of their own go to Talking Island.
fn teleport_home(world: &mut World, player: i32) {
    use data::enums::Race;
    let region = match crate::game_loop::helpers::player_race_or_human(world, player) {
        Race::Elf => "elf_town",
        Race::DarkElf => "darkelf_town",
        Race::Orc => "orc_town",
        Race::Dwarf => "dwarf_town",
        Race::Kamael => "kamael_town",
        _ => "talking_island_town",
    };
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll_index(64)
    } else {
        0
    };
    let Some(loc) = world.data.map_region.spawn_loc_by_region_name(region, pick) else {
        return;
    };
    tele_into(world, player, 0, loc, true);
}

/// `AdminTeleport`'s `//teleport_character <x> <y> <z>` — teleport the
/// targeted player to explicit coordinates. No coordinates at all is "Wrong
/// or no Coordinates given." and the character-teleport page; then a missing
/// or non-player target is `INVALID_TARGET`, the GM themself
/// `YOU_CANNOT_USE_THIS_ON_YOURSELF`, and too few or bad numbers nothing.
///
/// Java then calls `teleportCharacter(player, loc, null)`, whose first line
/// dereferences the null GM, so the command never teleported anyone — J,
/// fixed: it runs as `//recall` does ([`recall_to`]) with the GM's lines.
pub(super) fn admin_teleport_character(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    if args.is_empty() {
        send_message(world, client_id, "Wrong or no Coordinates given.");
        show_teleport_char_window(world, client_id, object_id);
        return;
    }
    let Some(player) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if player == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
        return;
    }
    let Some(spot) = coordinates(args) else {
        return;
    };
    recall_to(world, client_id, object_id, player, spot);
}

/// `AdminTeleport.showTeleportCharWindow` (`//show_teleport`): the coordinate
/// form for the targeted player, `INVALID_TARGET` without one.
fn show_teleport_char_window(world: &mut World, client_id: u32, object_id: i32) {
    let Some(player) = target::current_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = player_name_or_empty(world, player);
    let (gx, gy, gz) = position::pos_of(world, object_id).unwrap_or_default();
    let html = format!(
        "<html><title>Teleport Character</title><body>The character you will teleport is {name}.<br>\
         Co-ordinate x<edit var=\"char_cord_x\" width=110>Co-ordinate y<edit var=\"char_cord_y\" width=110>\
         Co-ordinate z<edit var=\"char_cord_z\" width=110>\
         <button value=\"Teleport\" action=\"bypass -h admin_teleport_character $char_cord_x $char_cord_y $char_cord_z\" \
         width=60 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         <button value=\"Teleport near you\" action=\"bypass -h admin_teleport_character {gx} {gy} {gz}\" \
         width=115 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         <center><button value=\"Back\" action=\"bypass -h admin_current_player\" width=40 height=15 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `AdminTeleport`'s `//recall_npc` — Java re-creates the targeted NPC's spawn
/// at the GM ("Created NAME on OLDOBJECTID."). A raid boss is moved through the
/// raid spawn table instead, keeping its HP and MP, with no line. A minion, a
/// grand boss or anything not an NPC is `INVALID_TARGET`.
pub(super) fn admin_recall_npc(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current_npc(world, object_id).filter(|&t| {
        !world
            .objects
            .has_component::<crate::game_loop::npc::minions::MinionOf>(&t)
            && npc::npc_template(world, t).is_none_or(|t| t.type_name != "GrandBoss")
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(npc_id) = world
        .objects
        .get_component::<Npc>(&target)
        .map(|n| n.npc_id)
    else {
        return;
    };
    let raid = npc::is_raid_npc(world, target);
    let vitals = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&target)
        .map(|v| (v.cur_hp, v.cur_mp));
    let Some(gm_pos) = position::maybe_position(world, object_id) else {
        return;
    };
    if !raid {
        // `spawn.getRespawnDelay() / 1000`, `deleteMe`, `stopRespawn`,
        // `deleteSpawn`, then a new permanent `Spawn` at the GM
        // (`addNewSpawn`), its respawn stopped when the delay is 0 or less.
        let respawn_secs = match world
            .objects
            .get_component::<data::model::npc::RuntimeSpawn>(&target)
        {
            Some(spawn) => spawn.respawn_secs,
            None => world
                .objects
                .get_component::<Npc>(&target)
                .map_or(0, |n| n.respawn_secs),
        };
        super::spawn::delete_spawn_line(world, target);
        npc::death::despawn_npc_by_oid(world, target);
        super::spawn::recall_runtime_npc(
            world,
            object_id,
            npc_id,
            (gm_pos.x, gm_pos.y, gm_pos.z),
            gm_pos.heading,
            respawn_secs,
        );
        let name = npc::npc_template_name(world, npc_id);
        send_message(world, client_id, &format!("Created {name} on {target}."));
        return;
    }
    npc::death::despawn_npc_by_oid(world, target);
    let spawned = super::spawn::place_npc(
        world,
        object_id,
        npc_id,
        (gm_pos.x, gm_pos.y, gm_pos.z),
        gm_pos.heading,
    );
    // `addNewSpawn(spawnDat, 0, curHP, curMP, true)`.
    if let (Some(oid), Some((hp, mp))) = (spawned, vitals)
        && let Some(v) = world
            .objects
            .get_component_mut::<data::model::components::stats::Vitals>(&oid)
    {
        v.cur_hp = hp;
        v.cur_mp = mp;
    }
}

/// `AdminTeleport`'s teleport HTML menus (`//show_moves`, `//show_moves_other`,
/// `//show_teleport`, `//tele`).
///
/// `//tele` is Java's `showTeleportWindow` → `move.htm`, the "Additional
/// Movement Options" window reached from the button of that name on
/// `teleports.htm`: the directional nudge pad, the click-to-move mode row, the
/// GM-speed row and the tele/walk coordinate box. It is a *different* page from
/// `teleports.htm` (`//show_moves`), and the directional `//go*` handlers
/// re-open it after each nudge, exactly as Java does.
///
/// `//show_teleport` is the character-teleport form
/// ([`show_teleport_char_window`]), not a page of its own.
pub(super) fn admin_teleport_menu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
) {
    let page = match command {
        "admin_show_teleport" => return show_teleport_char_window(world, client_id, object_id),
        "admin_show_moves_other" => "teleports/OtherLocations.htm",
        "admin_tele" => "move.htm",
        _ => "teleports.htm",
    };
    super::menu::show_admin_html(world, client_id, page);
}

/// The super-haste skill (`AdminSuperHaste.SUPER_HASTE_ID`), a movement-speed
/// buff applied to the GM.
const SUPER_HASTE_ID: i32 = 7029;

/// `AdminSuperHaste`'s `//superhaste` / `//speed <level> [seconds]` — stop any
/// super-haste on the GM (silently, or "removed" when level 0 takes a running
/// one off), then apply it at a level of 1..4, for `seconds` when given (Java
/// `applyEffects(…, time)`, 0 = the skill's own time). Any other whole level
/// only stops it; a missing or bad number is the usage line.
pub(super) fn admin_superhaste(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::game_loop::skills::effects::{FinishType, handle_buff_finish};

    let usage = "Usage: //superhaste <Effect level (0-4)> <Time in seconds>";
    let Some(level) = nth_arg::<i32>(args, 0) else {
        send_message(world, client_id, usage);
        return;
    };
    let affected = crate::game_loop::skills::abnormal::has_buff(world, object_id, SUPER_HASTE_ID);
    handle_buff_finish(
        world,
        object_id,
        SUPER_HASTE_ID,
        if level == 0 && affected {
            FinishType::Removed
        } else {
            FinishType::Normal
        },
    );
    if !(1..=4).contains(&level) {
        return;
    }
    let time = match args.get(1) {
        None => 0,
        Some(t) => {
            if let Ok(t) = t.parse::<i32>() {
                t
            } else {
                send_message(world, client_id, usage);
                return;
            }
        }
    };
    let Some(skill) = skill_by_id(world, SUPER_HASTE_ID, level) else {
        return;
    };
    if time > 0 {
        crate::game_loop::skills::effects::apply_continuous_effects(
            world,
            object_id,
            object_id,
            &skill,
            Some(time),
        );
    } else {
        crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    }
}

/// `AdminGoto.LOCATIONS`, in Java's `put` order. Two names are put twice
/// (`jail`, `ateliafortress`); the map keeps the later one, so lookups read
/// the table from the end.
const GOTO_LOCATIONS: &[(&str, (i32, i32, i32))] = &[
    ("gludio", (-14225, 123_540, -3121)),
    ("gludin", (-83063, 150_791, -3133)),
    ("giran", (82698, 148_638, -3473)),
    ("giranharbor", (47938, 186_864, -3420)),
    ("dion", (18748, 145_437, -3132)),
    ("hunter", (116_589, 76268, -2734)),
    ("huntervillage", (116_589, 76268, -2734)),
    ("hunters", (116_589, 76268, -2734)),
    ("huntersvillage", (116_589, 76268, -2734)),
    ("oren", (82321, 55139, -1529)),
    ("aden", (147_450, 27064, -2208)),
    ("ti", (-114_351, 255_286, -1520)),
    ("talkingisland", (-114_351, 255_286, -1520)),
    ("dwarf", (116_551, -182_493, -1525)),
    ("dwarfvillage", (116_551, -182_493, -1525)),
    ("dwarven", (116_551, -182_493, -1525)),
    ("dwarvenvillage", (116_551, -182_493, -1525)),
    ("orc", (-44211, -113_521, -241)),
    ("orcvillage", (-44211, -113_521, -241)),
    ("de", (12428, 16551, -4588)),
    ("delf", (12428, 16551, -4588)),
    ("darkelf", (12428, 16551, -4588)),
    ("darkelfvillage", (12428, 16551, -4588)),
    ("darkelven", (12428, 16551, -4588)),
    ("darkelvenvillage", (12428, 16551, -4588)),
    ("elf", (45873, 49288, -3064)),
    ("elfvillage", (45873, 49288, -3064)),
    ("elven", (45873, 49288, -3064)),
    ("elvenvillage", (45873, 49288, -3064)),
    ("kamael", (-116_934, 46616, 368)),
    ("kamaelvillage", (-116_934, 46616, 368)),
    ("ertheia", (-80353, 247_981, -3507)),
    ("ertheiavillage", (-80353, 247_981, -3507)),
    ("faeron", (-80353, 247_981, -3507)),
    ("faeronvillage", (-80353, 247_981, -3507)),
    ("floran", (17144, 170_156, -3502)),
    ("heine", (111_115, 219_017, -3547)),
    ("rune", (44070, -50243, -796)),
    ("runeharbor", (36839, -38435, -3640)),
    ("goddard", (147_725, -56517, -2780)),
    ("sc", (87358, -141_982, -1341)),
    ("schuttgart", (87358, -141_982, -1341)),
    ("magmeld", (207_320, 87617, -1112)),
    ("arcan", (207_320, 87617, -1112)),
    ("arena", (12312, 182_752, -3558)),
    ("racetrack", (12312, 182_752, -3558)),
    ("racetrackarena", (12312, 182_752, -3558)),
    ("gludioarena", (12312, 182_752, -3558)),
    ("gludinarena", (-86979, 142_402, -3643)),
    ("giranarena", (73890, 142_656, -3778)),
    ("coliseum", (147_451, 46728, -3410)),
    ("coloseum", (147_451, 46728, -3410)),
    ("jail", (-114_598, -249_431, -2984)),
    ("gm", (-114_542, -251_005, -2992)),
    ("gmroom", (-114_542, -251_005, -2992)),
    ("misc", (-113_360, -244_676, -15536)),
    ("jail", (80151, -15445, -1805)),
    ("fg", (188_611, 20588, -3696)),
    ("forbiddengateway", (188_611, 20588, -3696)),
    ("cemetary", (167_047, 20304, -3328)),
    ("toi1", (121_685, 15749, -3852)),
    ("toi2", (114_665, 12697, -3609)),
    ("toi3", (111_249, 16031, -2127)),
    ("toi4", (114_605, 19371, -645)),
    ("toi5", (117_996, 16103, 843)),
    ("toi6", (114_743, 19707, 1947)),
    ("toi7", (114_552, 12354, 2957)),
    ("toi8", (110_963, 16147, 3967)),
    ("toi9", (117_356, 18462, 4977)),
    ("toi10", (118_250, 15858, 5897)),
    ("toi11", (115_824, 17242, 6760)),
    ("toi12", (113_288, 14692, 7997)),
    ("toi13", (115_322, 16756, 9007)),
    ("valleyofsaints", (65797, -71510, -3744)),
    ("forestofthedead", (52107, -54328, -3158)),
    ("beastfarm", (43805, -88010, -2780)),
    ("hotsprings", (144_880, -113_468, -2560)),
    ("rainbowsprings", (139_997, -124_860, -1896)),
    ("ketra", (146_990, -67128, -3640)),
    ("varka", (125_740, -40864, -3736)),
    ("it", (186_699, -75915, -2826)),
    ("imperialtomb", (186_699, -75915, -2826)),
    ("pagan", (36603, -51202, 712)),
    ("pagantemple", (36603, -51202, 712)),
    ("denofevil", (68693, -110_438, -1946)),
    ("mithrilmines", (171_946, -173_352, 3440)),
    ("pi", (10468, -24569, -3650)),
    ("primeval", (10468, -24569, -3650)),
    ("primevalisle", (10468, -24569, -3650)),
    ("primevalisland", (10468, -24569, -3650)),
    ("gracia", (-186_742, 244_167, 2670)),
    ("atelia", (-47803, 60858, -3229)),
    ("ateliafortress", (-47803, 60858, -3229)),
    ("ateliafortress", (-47803, 60858, -3229)),
    ("gardenofspirits", (-50592, 83219, -5134)),
    ("qa", (-21610, 181_594, -5734)),
    ("queenant", (-21610, 181_594, -5734)),
    ("antqueen", (-21610, 181_594, -5734)),
    ("core", (17723, 108_915, -6493)),
    ("orfen", (55024, 17368, -5412)),
    ("zaken", (55312, 219_168, -3223)),
    ("baium", (115_213, 16623, 10080)),
    ("antharas", (183_409, 114_824, -8020)),
    ("valakas", (213_896, -115_436, -1644)),
    ("teza", (174_238, -88011, -5115)),
    ("tezza", (174_238, -88011, -5115)),
    ("frintezza", (174_238, -88011, -5115)),
    ("tiat", (-247_012, 251_804, 4340)),
    ("freya", (114_712, -114_811, -11210)),
    ("tauti", (-147_691, 152_740, -14059)),
    ("kimerian", (208_112, 87344, -1027)),
    ("istina", (-178_445, 147_152, 2131)),
    ("octavis", (210_649, 50508, -8398)),
    ("lindvior", (48450, -30337, -1681)),
    ("trasken", (79037, -182_329, -9897)),
    ("spezion", (175_471, 148_183, -11652)),
    ("kelbim", (-55059, 52009, -2161)),
    ("helios", (92771, 161_909, 3494)),
];

/// `AdminGoto`'s `//goto <area|player|npc>`: a named area, then an online
/// player, then `//list_positions <name> 1` (the NPC's first spawn).
///
/// **F161:** Java strips `"admin_goto "` from the command, so a bare
/// `//goto` keeps the whole word, misses its usage check, and goes looking
/// for an NPC called "`admin_goto`". Here no argument is the usage line.
pub(super) fn admin_goto(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let target_name = args.join(" ").to_lowercase();
    let compact = target_name.replace(' ', "");
    if compact.is_empty() {
        send_message(
            world,
            client_id,
            "Usage: //goto <area name, player name, npc name or npc id>",
        );
        return;
    }
    if let Some(&(_, (x, y, z))) = GOTO_LOCATIONS.iter().rev().find(|(n, _)| *n == compact) {
        crate::game_loop::death::teleport_player(world, object_id, x, y, z);
        send_message(world, client_id, "You have been teleported.");
        return;
    }
    if let Some(found) = super::lookup::find_online_player(world, &compact)
        && found != object_id
    {
        if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(world, found) {
            crate::game_loop::death::teleport_player(world, object_id, x, y, z);
        }
        send_message(world, client_id, "You have been teleported.");
        return;
    }
    let mut list_args: Vec<&str> = target_name.split_whitespace().collect();
    list_args.push("1");
    super::spawn::admin_list_spawns(world, client_id, object_id, &list_args, true);
}
