//! `AdminGrandBoss` — the Game panel's "Grand Boss Info" button. `//grandboss`
//! opens a boss menu; `//grandboss <id>` shows one boss's status / respawn time
//! / players-in-zone from [`crate::model::grand_boss`] (the `grandboss_data`
//! slice loaded at boot). The per-boss panels' buttons
//! (`//grandboss_skip|respawn|minions|abort`) drive the Antharas, Baium and
//! Trasken scripts (`notifyEvent`).
//!
//! Round 21: the buttons of Antharas and Baium answered with a reproduced
//! `NullPointerException`, from an older build whose script lookup returned
//! null; the target's `ScriptManager.getScript` finds both. The Core, Orfen,
//! Queen Ant and Valakas pages counted no players ("Zone not found!") though
//! Java names a zone for each of them, and the menu's Orfen button (29325)
//! answered "Wrong ID!".

use super::send_message;
use crate::game_loop::npc::bosses::{antharas, baium};
use crate::world::World;

// Boss NPC ids and zones (Java `AdminGrandBoss` constants).
const ANTHARAS: i32 = antharas::ANTHARAS;
/// `AdminGrandBoss.ANTHARAS_ZONE` — the Antharas Nest `NoRestartZone`.
const ANTHARAS_ZONE: i32 = 70050;
const BAIUM: i32 = baium::BAIUM;
/// `AdminGrandBoss.BAIUM_ZONE`.
const BAIUM_ZONE: i32 = 70051;
const BELETH: i32 = crate::scripts::beleth::BELETH;
const CORE: i32 = 29006;
const CORE_ZONE: i32 = 12007;
const HELIOS: i32 = crate::scripts::helios::HELIOS;
const KELBIM: i32 = crate::scripts::kelbim::KELBIM;
const LINDVIOR: i32 = crate::scripts::lindvior::LINDVIOR;
/// The Orfen of `grandboss_data` and the Orfen script.
const ORFEN: i32 = 29014;
/// J, fixed: Java's `ORFEN` is 29325, which the menu's button sends but no
/// `grandboss_data` row carries, so its page threw. It shows the 29014 row.
const ORFEN_PANEL: i32 = 29325;
const ORFEN_ZONE: i32 = 12013;
const QUEENANT: i32 = 29001;
const QUEENANT_ZONE: i32 = 12012;
const TRASKEN: i32 = crate::scripts::trasken::TRASKEN;
const VALAKAS: i32 = 29028;
const VALAKAS_ZONE: i32 = 12010;

/// The bosses the panel knows (Java `Arrays.asList(...)` in `manageHtml`).
const PANEL_BOSSES: [i32; 11] = [
    ANTHARAS, BAIUM, BELETH, CORE, HELIOS, KELBIM, LINDVIOR, ORFEN, QUEENANT, TRASKEN, VALAKAS,
];

/// `//grandboss` — no arg opens the boss list; `//grandboss <id>` shows one
/// boss's status page (Java `AdminGrandBoss.admin_grandboss`).
pub(super) fn admin_grandboss(world: &mut World, client_id: u32, args: &[&str]) {
    match args.first() {
        None => super::menu::show_admin_html(world, client_id, "grandboss/grandboss.htm"),
        Some(id_str) => match id_str.parse::<i32>() {
            Ok(id) => manage_html(world, client_id, id),
            // Java `Integer.parseInt` throws → dispatcher catch (no page shown).
            Err(_) => exec_exception_nfe(world, client_id, "admin_grandboss", args, id_str),
        },
    }
}

/// Java `AdminGrandBoss.manageHtml`: render one boss's status page.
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

    // Java `GrandBossManager.getStatus` → -1 when the boss isn't stored.
    let status = world
        .grand_bosses
        .get(&boss_id)
        .map(|b| b.status)
        .unwrap_or(-1);
    let respawn = world
        .grand_bosses
        .get(&boss_id)
        .map(|b| b.respawn_time)
        .unwrap_or(0);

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

    // Antharas/Valakas/Baium/Trasken/Beleth/Lindvior/Helios/Kelbim have a 4-state lifecycle (dead == 3); the others
    // are alive/dead (dead == 1). Java's default text is "Unk <status>".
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

    // `bossZone != null ? bossZone.getPlayersInside().size() : "Zone not found!"`.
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

/// The zone Java pairs with each panel boss.
fn boss_zone_id(boss_id: i32) -> i32 {
    match boss_id {
        ANTHARAS => ANTHARAS_ZONE,
        BAIUM => BAIUM_ZONE,
        BELETH => crate::scripts::beleth::CHAMBER,
        CORE => CORE_ZONE,
        HELIOS => crate::scripts::helios::THRONE,
        KELBIM => crate::scripts::kelbim::CASTLE,
        LINDVIOR => crate::scripts::lindvior::LAIR,
        ORFEN => ORFEN_ZONE,
        QUEENANT => QUEENANT_ZONE,
        TRASKEN => crate::scripts::trasken::LAIR,
        _ => VALAKAS_ZONE,
    }
}

/// `//grandboss_skip|respawn|minions|abort <id>` — the per-boss panel's action
/// buttons: skip for Antharas; respawn and abort for Antharas, Baium and
/// Trasken; minions for Antharas and Baium. Each script answers the GM itself;
/// all but `minions` then redraw the boss's page.
pub(super) fn admin_grandboss_action(
    world: &mut World,
    client_id: u32,
    command: &str,
    args: &[&str],
) {
    // "admin_grandboss_skip" → "grandboss_skip" for the usage line.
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
            Some(Some(crate::scripts::trasken::admin_respawn(world)))
        }
        ("admin_grandboss_minions", ANTHARAS) => Some(Some(antharas::admin_despawn_minions(world))),
        ("admin_grandboss_minions", BAIUM) => Some(Some(baium::admin_despawn_minions(world))),
        ("admin_grandboss_abort", ANTHARAS) => Some(Some(antharas::admin_abort(world))),
        ("admin_grandboss_abort", BAIUM) => Some(Some(baium::admin_abort(world))),
        ("admin_grandboss_abort", TRASKEN) => {
            Some(Some(crate::scripts::trasken::admin_abort(world)))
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

/// `AdminCommandHandler`'s `catch (RuntimeException)` message (Java prints
/// `"Exception during execution of  '<full>': " + e` — note the two spaces
/// after "of") for an `Integer.parseInt` `NumberFormatException`.
pub(super) fn exec_exception_nfe(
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

/// Format epoch millis as `yyyy-MM-dd HH:mm:ss` (Java `SimpleDateFormat`). UTC,
/// matching the port's convention (Java uses the server-local zone; the port is
/// UTC throughout — see `reco`'s daily-reset note). Civil date via Hinnant's
/// days-from-epoch algorithm.
pub(super) fn format_epoch_millis(ms: i64) -> String {
    let (y, m, d, hh, mm, ss) = commons::util::civil_from_millis(ms);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}")
}
