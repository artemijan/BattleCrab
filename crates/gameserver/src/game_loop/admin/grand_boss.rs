use super::send_message;
use crate::game_loop::npc::bosses::{antharas, baium, grand_boss};
use crate::game_loop::world::World;

const ANTHARAS: i32 = antharas::ANTHARAS;
const ANTHARAS_ZONE: i32 = 70050;
const BAIUM: i32 = baium::BAIUM;
const BAIUM_ZONE: i32 = 70051;
const BELETH: i32 = grand_boss::BELETH;
const CORE: i32 = 29006;
const CORE_ZONE: i32 = 12007;
const HELIOS: i32 = grand_boss::HELIOS;
const KELBIM: i32 = grand_boss::KELBIM;
const LINDVIOR: i32 = grand_boss::LINDVIOR;
const ORFEN: i32 = 29014;
/// The menu's Orfen button sends 29325, which no `grandboss_data` row has; its
/// page shows the 29014 row.
const ORFEN_PANEL: i32 = 29325;
const ORFEN_ZONE: i32 = 12013;
const QUEENANT: i32 = 29001;
const QUEENANT_ZONE: i32 = 12012;
const TRASKEN: i32 = grand_boss::TRASKEN;
const VALAKAS: i32 = 29028;
const VALAKAS_ZONE: i32 = 12010;

const PANEL_BOSSES: [i32; 11] = [
    ANTHARAS, BAIUM, BELETH, CORE, HELIOS, KELBIM, LINDVIOR, ORFEN, QUEENANT, TRASKEN, VALAKAS,
];

pub(super) fn admin_grandboss(world: &mut World, client_id: u32, args: &[&str]) {
    match args.first() {
        None => super::menu::show_admin_html(world, client_id, "grandboss/grandboss.htm"),
        Some(id_str) => match id_str.parse::<i32>() {
            Ok(id) => manage_html(world, client_id, id),
            Err(_) => exec_exception_nfe(world, client_id, "admin_grandboss", args, id_str),
        },
    }
}

fn manage_html(world: &mut World, client_id: u32, boss_id: i32) {
    let boss_id = if boss_id == ORFEN_PANEL {
        ORFEN
    } else {
        boss_id
    };
    if !PANEL_BOSSES.contains(&boss_id) {
        send_message(world, client_id, "Wrong ID!");
        return;
    }

    // -1 when the boss isn't stored.
    let status = world.grand_bosses.get(&boss_id).map_or(-1, |b| b.status);
    let respawn = world
        .grand_bosses
        .get(&boss_id)
        .map_or(0, |b| b.respawn_time);

    let html_patch = match boss_id {
        ANTHARAS => "grandboss/grandboss_antharas.htm",
        VALAKAS => "grandboss/grandboss_valakas.htm",
        BAIUM => "grandboss/grandboss_baium.htm",
        QUEENANT => "grandboss/grandboss_queenant.htm",
        ORFEN => "grandboss/grandboss_orfen.htm",
        CORE => "grandboss/grandboss_core.htm",
        TRASKEN => "grandboss/grandboss_trasken.htm",
        BELETH => "grandboss/grandboss_beleth.htm",
        LINDVIOR => "grandboss/grandboss_lindvior.htm",
        HELIOS => "grandboss/grandboss_helios.htm",
        KELBIM => "grandboss/grandboss_kelbim.htm",
        _ => unreachable!(),
    };

    // Bosses with a 4-state lifecycle are dead at status 3, the others at 1.
    let (text, color, dead_status) = if [
        ANTHARAS, VALAKAS, BAIUM, TRASKEN, BELETH, LINDVIOR, HELIOS, KELBIM,
    ]
    .contains(&boss_id)
    {
        let (t, c) = match status {
            0 => ("Alive", "00FF00"),
            1 => ("Waiting", "FFFF00"),
            2 => ("In Fight", "FF9900"),
            3 => ("Dead", "FF0000"),
            _ => ("", "FFFFFF"),
        };
        (
            if t.is_empty() {
                format!("Unk {status}")
            } else {
                t.to_string()
            },
            c,
            3,
        )
    } else {
        let (t, c) = match status {
            0 => ("Alive", "00FF00"),
            1 => ("Dead", "FF0000"),
            _ => ("", "FFFFFF"),
        };
        (
            if t.is_empty() {
                format!("Unk {status}")
            } else {
                t.to_string()
            },
            c,
            1,
        )
    };

    let respawn_str = if status == dead_status {
        format_epoch_millis(respawn)
    } else {
        "Already respawned!".to_string()
    };

    let zone_id = boss_zone_id(boss_id);
    let players_inside = if world.data.zone_data.by_id(zone_id).is_some() {
        crate::game_loop::space::zones::players_in_zone(world, zone_id)
            .len()
            .to_string()
    } else {
        "Zone not found!".to_string()
    };

    let replacements = [
        ("bossStatus", text),
        ("bossColor", color.to_string()),
        ("respawnTime", respawn_str),
        ("playersInside", players_inside),
    ];
    super::menu::show_admin_html_replace(world, client_id, html_patch, &replacements);
}

fn boss_zone_id(boss_id: i32) -> i32 {
    match boss_id {
        ANTHARAS => ANTHARAS_ZONE,
        BAIUM => BAIUM_ZONE,
        BELETH => grand_boss::BELETH_CHAMBER,
        CORE => CORE_ZONE,
        HELIOS => grand_boss::HELIOS_THRONE,
        KELBIM => grand_boss::KELBIM_CASTLE,
        LINDVIOR => grand_boss::LINDVIOR_LAIR,
        ORFEN => ORFEN_ZONE,
        QUEENANT => QUEENANT_ZONE,
        TRASKEN => grand_boss::TRASKEN_LAIR,
        _ => VALAKAS_ZONE,
    }
}

pub(super) fn admin_grandboss_action(
    world: &mut World,
    client_id: u32,
    command: &str,
    args: &[&str],
) {
    let usage_name = command.strip_prefix("admin_").unwrap_or(command);
    let Some(id_str) = args.first() else {
        send_message(world, client_id, &format!("Usage: //{usage_name} Id"));
        return;
    };
    let Ok(id) = id_str.parse::<i32>() else {
        exec_exception_nfe(world, client_id, command, args, id_str);
        return;
    };
    let answer = match (command, id) {
        ("admin_grandboss_skip", ANTHARAS) => Some(Some(antharas::admin_skip_waiting(world))),
        ("admin_grandboss_respawn", ANTHARAS) => Some(Some(antharas::admin_respawn(world))),
        ("admin_grandboss_respawn", BAIUM) => Some(baium::admin_respawn(world)),
        ("admin_grandboss_respawn", TRASKEN) => {
            Some(Some((world.script_hooks.trasken_admin_respawn)(world)))
        }
        ("admin_grandboss_minions", ANTHARAS) => Some(Some(antharas::admin_despawn_minions(world))),
        ("admin_grandboss_minions", BAIUM) => Some(Some(baium::admin_despawn_minions(world))),
        ("admin_grandboss_abort", ANTHARAS) => Some(Some(antharas::admin_abort(world))),
        ("admin_grandboss_abort", BAIUM) => Some(Some(baium::admin_abort(world))),
        ("admin_grandboss_abort", TRASKEN) => {
            Some(Some((world.script_hooks.trasken_admin_abort)(world)))
        }
        _ => None,
    };
    let Some(answer) = answer else {
        send_message(world, client_id, "Wrong ID!");
        return;
    };
    if let Some(text) = answer {
        send_message(world, client_id, text);
    }
    if command != "admin_grandboss_minions" {
        manage_html(world, client_id, id);
    }
}

pub(crate) fn exec_exception_nfe(
    world: &World,
    client_id: u32,
    command: &str,
    args: &[&str],
    bad: &str,
) {
    let full = std::iter::once(command)
        .chain(args.iter().copied())
        .collect::<Vec<_>>()
        .join(" ");
    send_message(
        world,
        client_id,
        &format!(
            "Exception during execution of  '{full}': java.lang.NumberFormatException: For input string: \"{bad}\""
        ),
    );
}

/// UTC.
pub(super) fn format_epoch_millis(ms: i64) -> String {
    let (y, m, d, hh, mm, ss) = commons::util::civil_from_millis(ms);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}
