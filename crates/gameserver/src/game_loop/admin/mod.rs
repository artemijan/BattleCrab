//! Admin / GM command framework — port of `handler/AdminCommandHandler` plus
//! the two dispatch paths that reach it: `SendBypassBuildCmd` (the `//command`
//! bar, client opcode 0x74) and an `admin_`-prefixed `RequestBypassToServer`
//! (the admin HTML-menu buttons). Per-command required access level and the
//! confirm flag come from [`AdminData`](crate::data::AdminData) (G13.A).
//!
//! Command bodies live in the subsystem modules below, grouped by the feature
//! they drive, and are routed by [`dispatch`]. Handlers whose backing subsystem
//! is not ported yet (sieges, olympiad, instances… — G13.C) are simply absent:
//! they are still gated correctly by the access table and reach the "not
//! implemented" path rather than crashing.

use crate::game_loop::helpers::{maybe_object_name, send_message, send_to_client};
use commons::audit;
use serde_json::json;
use tracing::warn;

use crate::enums::AdminTeleportType;
use crate::model::Player;
use crate::model::inventory::PaperdollSlot;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;

mod announcements;
mod castle;
mod character;
mod clan_hall;
pub(crate) mod cursed_weapons;
pub(crate) mod debug_draw;
pub(crate) mod editchar;
pub(crate) mod effects;
mod events;
mod fences;
mod fight_calculator;
pub(crate) mod flags;
mod fort_siege;
mod geo_editor;
pub(crate) mod gm_util;
pub(crate) mod grand_boss;
mod guard;
pub(crate) mod hero;
mod instance;
mod items;
pub(crate) mod menu;
pub(crate) mod missing_htmls;
pub(crate) mod moderation;
pub(crate) mod mounts;
pub(crate) mod npc_info;
mod olympiad;
mod pforge;
mod pledge;
mod points;
pub(crate) mod premium;
pub(crate) mod shift_click;
mod skills;
pub(crate) mod spawn;
mod spawn_file;
pub(crate) mod teleport;
pub(crate) mod transforms;
pub(crate) mod vitals;
mod world_cmds;
pub(crate) mod zone_build;

// The command bodies and the small enums the dispatch table names live in the
// modules above; glob them in so `dispatch` reads as one flat routing table.
use castle::*;
use character::*;
use cursed_weapons::*;
use editchar::*;
use effects::*;
use flags::*;
use gm_util::*;
use grand_boss::*;
use hero::*;
use menu::*;

// The enter-world GM startup block (`EnterWorld.runImpl`) is driven from
// `lobby::handle_enter_world`, so re-export it out of the admin module.
pub(crate) use flags::apply_gm_startup;
// `SkillList` resends aren't admin-only either: the cursed-weapon login restore
// (`game_loop::items::cursed_weapon`) grants a skill outside any GM command.
pub(crate) use skills::refresh_skill_list;
pub(crate) use world_cmds::{begin_shutdown, server_shutdown_tick};

use instance::*;
use items::*;
use moderation::*;
use mounts::*;
use pledge::*;
use points::*;
use premium::*;
use skills::*;
use spawn::*;
use teleport::*;
use transforms::*;
use vitals::*;
use world_cmds::*;

// Sibling `game_loop` modules the command bodies reach through `super::`. Before
// `admin` became a folder these were plain `super::` siblings; re-importing them
// here keeps every `super::helpers::…` / `super::death::…` call in the bodies
// resolving (a child's `super` now points at this module).
use crate::game_loop::combat::{death, target};
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::space::visibility;
use crate::game_loop::{clans, helpers, party};
/// Java `AdminCommandHandler.useAdminCommand`. `full` is the whole command
/// string *including* the `admin_` prefix, e.g. `"admin_heal 100"`.
///
/// Java runs the body on a threadpool task (server-freeze protection); the game
/// loop is single-threaded here, so it runs inline.
pub(crate) fn use_admin_command(world: &mut World, client_id: u32, full: &str, use_confirm: bool) {
    let Some(ClientSession::InGame(session)) = world.clients.get(&client_id) else {
        return;
    };
    let object_id = session.player_object_id();
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };

    // Java `if (!player.isGM()) return;` — silent, no message.
    if !player.is_gm(&world.data) {
        return;
    }
    let access_level = player.access_level;

    // Command word = the first whitespace-delimited token (Java
    // `fullCommand.split(" ")[0]`); the rest are arguments. Lowercased so both
    // the access table and the dispatch below are case-insensitive, matching
    // L2J's `switch (actualCommand.toLowerCase())` (camelCase commands like
    // `admin_deleteNpcByObjectId` otherwise miss the lowercase dispatch arms).
    let command = full
        .split_whitespace()
        .next()
        .unwrap_or(full)
        .to_ascii_lowercase();
    let display = command
        .strip_prefix("admin_")
        .unwrap_or(&command)
        .to_string();

    // Handler existence (Java `getHandler(command) == null`). The "known" set
    // is the AdminCommands.xml command table — but Java's `AdminData.hasAccess`
    // **auto-grants unlisted commands to the highest access level** (the dist
    // xml genuinely lacks e.g. `admin_settargetable`, which AdminEffects
    // registers), so a top-level GM's unlisted command falls through to the
    // dispatch instead of "does not exist".
    // `admin_` alone (an empty `//` command) has no handler at any level.
    if display.is_empty()
        || (!world.data.admin.has_command(&command)
            && !world.data.admin.has_access(&command, access_level))
    {
        send_message(
            world,
            client_id,
            &format!("The command '{display}' does not exist!"),
        );
        warn!("No handler registered for admin command '{command}'.");
        return;
    }

    // Access rights (Java `AdminData.hasAccess`).
    if !world.data.admin.has_access(&command, access_level) {
        send_message(
            world,
            client_id,
            "You don't have the access rights to use this command!",
        );
        warn!("Object {object_id} tried admin command '{command}' without proper access level.");
        return;
    }

    // Confirmation dialog (Java `AdminData.requireConfirm`): prompt and defer
    // the real execution to the `DlgAnswer` reply (handled in `handle_dlg_answer`).
    if use_confirm && world.data.admin.require_confirm(&command) {
        send_to_client(
            world,
            client_id,
            // Java reads "want execute" — a typo in Java's text. J, fixed:
            // the port prints what Java means (rounds 14, 23).
            server_packets::confirm_dlg_text(&format!(
                "Are you sure you want to execute command '{display}' ?"
            )),
        );
        if let Some(ClientSession::InGame(session)) = world.clients.get_mut(&client_id) {
            session.set_admin_confirm(full.to_string());
        }
        return;
    }

    // GMAudit (Java `AdminCommandHandler` → `GMAudit.auditGMAction`, gated by
    // `Config.GMAUDIT`). Java resolves the GM's current target here and records
    // "no-target" when nothing is selected; the record goes to the never-dropped
    // audit sink, not the diagnostic log.
    if world.cfg.general.gm_audit {
        let target = target_display_name(world, object_id);
        if let Some(p) = world.objects.get_component::<Player>(&object_id) {
            audit::record(
                audit::Category::GmAudit,
                json!({
                    "gm": p.name,
                    "gm_oid": object_id,
                    "command": full,
                    "target": target,
                }),
            );
        }
    }

    // A gated-but-unimplemented command (G13.C) lands on the `false` arm.
    // Java times the body and tells the GM when it ran past 5 s; it runs on
    // its own thread there, inline here, so the reading is the tick's own
    // stall.
    let begin = std::time::Instant::now();
    if !dispatch(world, client_id, object_id, &command, full) {
        send_message(
            world,
            client_id,
            &format!("Admin command '{display}' is not implemented yet."),
        );
    }
    let runtime = begin.elapsed().as_millis() as i64;
    if runtime > 5000 {
        send_message(
            world,
            client_id,
            &format!(
                "The execution of '{full}' took {}.",
                commons::util::format_duration(runtime)
            ),
        );
    }
}

/// `RequestGmList` (0x8B) → `AdminData.sendListToPlayer` — the `/gmlist` chat
/// command, answered as plain system messages rather than a window.
///
/// `includeHidden` is `player.isGM()`, so **who is asking changes the answer**:
/// a GM sees every GM with `" (invis)"` appended to the hidden ones, and a
/// plain player sees only the unhidden. On this dist `GMStartupAutoList =
/// False` makes every GM hidden (see [`flags::register_gm`]), so a player's
/// `/gmlist` always lands on "there are no GMs currently visible" even with a
/// GM standing next to them. That is Java's behaviour here, not a stub.
pub(crate) fn handle_request_gm_list(world: &mut World, client_id: u32) {
    let Some(asker) = world.player_oid(client_id) else {
        return;
    };
    let include_hidden = world
        .objects
        .get_component::<Player>(&asker)
        .is_some_and(|p| p.is_gm(&world.data));
    // Java iterates a ConcurrentHashMap, so its order is unspecified; sorted
    // by name here so the list reads the same twice running.
    let mut names: Vec<String> = world
        .in_game_player_oids()
        .filter_map(|oid| world.objects.get_component::<Player>(&oid))
        .filter(|p| p.is_gm(&world.data))
        .filter(|p| include_hidden || !p.gm_hidden)
        .map(|p| {
            if p.gm_hidden {
                format!("{} (invis)", p.name)
            } else {
                p.name.clone()
            }
        })
        .collect();
    names.sort();
    if names.is_empty() {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THERE_ARE_NO_GMS_CURRENTLY_VISIBLE_IN_THE_PUBLIC_LIST_AS_THEY_MAY_BE_PERFORMING_OTHER_FUNCTIONS_AT_THE_MOMENT,
        );
        return;
    }
    helpers::send_sm_bare_to_client(world, client_id, sm_ids::GM_LIST);
    for name in names {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::GM_C1,
            &[server_packets::SmParam::Text(name)],
        );
    }
}

/// Port of `clientpackets/DlgAnswer` narrowed to the admin-confirm case (the
/// only `ConfirmDlg` this server sends; door/summon/offline-play/olympiad
/// dialogs are unported). On the echoed `S1_3` id, the pending command is
/// consumed and — on "yes" — re-run with confirmation disabled (Java
/// `useAdminCommand(player, cmd, false)`).
pub(crate) fn handle_dlg_answer(
    world: &mut World,
    client_id: u32,
    answer: crate::network::client_packets::social::DlgAnswer,
) {
    if answer.message_id != server_packets::S1_3_MESSAGE_ID {
        return;
    }
    let pending = match world.clients.get_mut(&client_id) {
        Some(ClientSession::InGame(session)) => session.take_admin_confirm(),
        _ => return,
    };
    let Some(command) = pending else { return };
    if answer.answer == 1 {
        use_admin_command(world, client_id, &command, false);
    }
}

/// `AdminPetition`'s `Integer.parseInt(command.split(" ")[1])`, -1 when the
/// id is missing or not a number.
fn petition_id(full: &str) -> i32 {
    match full.split(' ').nth(1).map(str::parse) {
        Some(Ok(id)) => id,
        _ => -1,
    }
}

/// Route a resolved + authorized command to its body. Returns `false` when the
/// command has no body yet (gated but unported — G13.C).
fn dispatch(world: &mut World, client_id: u32, object_id: i32, command: &str, full: &str) -> bool {
    // Arguments = the whitespace-delimited tokens after the command word.
    let args: Vec<&str> = full.split_whitespace().skip(1).collect();
    match command {
        // The `//admin` GM menu (`AdminAdmin.showMainPage`): main + the six
        // sub-panels. Their buttons route back through the `admin_` bypass.
        "admin_admin" | "admin_admin1" | "admin_admin2" | "admin_admin3" | "admin_admin4"
        | "admin_admin5" | "admin_admin6" | "admin_admin7" => {
            admin_admin(world, client_id, command)
        }
        "admin_serverinfo" => admin_serverinfo(world, client_id),
        // `AdminManor` — the manor status page (`game_menu.htm`'s "Manor info").
        "admin_manor" => admin_manor(world, client_id),
        // Instances (G27) — the `AdminInstance` panel: overview, template list /
        // detail, and create / teleport / destroy.
        "admin_instance" | "admin_instances" => admin_instance_panel(world, client_id),
        // Note: the overview page's "Show me all templates" button fires
        // `admin_listinstances`, which retail's AdminCommands.xml never
        // registers — so that button is inert in retail too; only
        // `admin_instancelist` (or typing `//instancelist`) reaches the list.
        "admin_instancelist" => admin_instance_list(world, client_id, &args),
        "admin_instancecreate" => admin_instance_create(world, client_id, object_id, &args),
        "admin_instanceteleport" => admin_instance_teleport(world, client_id, object_id, &args),
        "admin_instancedestroy" => admin_instance_destroy(world, client_id, &args),
        "admin_event_menu"
        | "admin_event_start"
        | "admin_event_stop"
        | "admin_event_start_menu"
        | "admin_event_stop_menu"
        | "admin_event_bypass" => events::admin_events(world, client_id, command, &args),
        "admin_heal" => admin_heal(world, client_id, object_id, &args),
        "admin_kill" => admin_kill(world, client_id, object_id, &args, false),
        "admin_kill_monster" => admin_kill(world, client_id, object_id, &args, true),
        "admin_res" => admin_res(world, client_id, object_id, &args),
        "admin_res_monster" => admin_res_monster(world, client_id, object_id, &args),
        "admin_gmspeed" => admin_gmspeed(world, client_id, object_id, &args),
        // Super-haste movement buff (self).
        "admin_superhaste" | "admin_speed" => admin_superhaste(world, client_id, object_id, &args),
        "admin_superhaste_menu" | "admin_speed_menu" => {
            show_admin_html(world, client_id, "gm_menu.htm")
        }
        // Directional self-nudge.
        "admin_gonorth" => admin_go(world, client_id, object_id, "north", &args),
        "admin_gosouth" => admin_go(world, client_id, object_id, "south", &args),
        "admin_goeast" => admin_go(world, client_id, object_id, "east", &args),
        "admin_gowest" => admin_go(world, client_id, object_id, "west", &args),
        "admin_goup" => admin_go(world, client_id, object_id, "up", &args),
        "admin_godown" => admin_go(world, client_id, object_id, "down", &args),
        // Move GM to coords / send a player home / teleport a player to coords.
        "admin_walk" => admin_walk(world, client_id, object_id, &args),
        "admin_sendhome" => admin_sendhome(world, client_id, object_id, &args),
        "admin_teleport_character" => admin_teleport_character(world, client_id, object_id, &args),
        "admin_recall_npc" => admin_recall_npc(world, client_id, object_id),
        // Teleport HTML menus — `admin_tele` is the "Additional Movement
        // Options" window (`move.htm`), NOT a coordinate teleport.
        "admin_show_moves" | "admin_show_moves_other" | "admin_show_teleport" | "admin_tele" => {
            admin_teleport_menu(world, client_id, object_id, command)
        }
        // AdminRide — strider/wolf/wyvern are mounts; horse/bike are transforms.
        "admin_ride_strider" => admin_ride(world, client_id, object_id, Mount::Strider),
        "admin_ride_wolf" => admin_ride(world, client_id, object_id, Mount::Wolf),
        "admin_ride_wyvern" => admin_ride(world, client_id, object_id, Mount::Wyvern),
        "admin_ride_horse" => admin_ride_transform(world, client_id, object_id, 106),
        "admin_ride_bike" => admin_ride_transform(world, client_id, object_id, 20001),
        "admin_unride" | "admin_unride_strider" | "admin_unride_wolf" | "admin_unride_wyvern" => {
            admin_dismount_or_untransform(world, object_id)
        }
        // AdminTransform.
        "admin_transform" => admin_transform(world, client_id, object_id, &args),
        "admin_untransform" => admin_untransform(world, client_id, object_id),
        // `AdminTransform`: the Effects panel's "Transform" button opens the
        // transform sub-page, not the main GM menu (Java
        // `AdminHtml.showAdminHtml(activeChar, "transform.htm")`).
        "admin_transform_menu" => show_admin_html(world, client_id, "transform.htm"),
        // "Teleport" main-menu button: coords → teleport, empty → teleports.htm.
        "admin_move_to" => admin_move_to(world, client_id, object_id, &args),
        // Self-teleport to explicit coordinates.
        "admin_teleport" => admin_teleport_coords(world, client_id, object_id, &args),
        // Bring a player to the GM.
        "admin_recall" => admin_recall(world, client_id, object_id, &args),
        // Send the GM to a *named* player (`//teleto` uses the current target).
        "admin_teleportto" => admin_teleportto(world, client_id, object_id, &args),
        // "Additional Movement Options" click-to-move latches (`move.htm`'s
        // "Move:" row). `//instant_move` is a command of its own; the other
        // three ride on `//teleto <word>`.
        "admin_instant_move" => {
            admin_teleto_mode(world, client_id, object_id, AdminTeleportType::Demonic)
        }
        // Only the `//teleto` spelling carries the mode words in Java; the two
        // aliases are the plain teleport-to-character forms.
        "admin_teleto" => match args.first().copied() {
            Some("sayune") => {
                admin_teleto_mode(world, client_id, object_id, AdminTeleportType::Sayune)
            }
            Some("charge") => {
                admin_teleto_mode(world, client_id, object_id, AdminTeleportType::Charge)
            }
            Some("end") => {
                admin_teleto_mode(world, client_id, object_id, AdminTeleportType::Normal)
            }
            // Java's arms are exact matches on the three mode words; a bare
            // `//teleto` (or any other word) falls off the if-chain.
            _ => {}
        },
        // `AdminTeleport.teleportToCharacter` on the current target. Its
        // namesake `//teleportto <name>` is a *different* command — by name,
        // dispatched above.
        "admin_teleport_to_character" => admin_teleport_to_character(world, client_id, object_id),
        // Create an item on the GM.
        "admin_create_item" => admin_create_item(world, client_id, object_id, &args),
        // Create a named coin (adena/alt currencies) on the GM.
        "admin_create_coin" => admin_create_coin(world, client_id, object_id, &args),
        // Item / enchant HTML menus.
        "admin_itemcreate" => admin_item_menu(world, client_id, "itemcreation.htm"),
        "admin_enchant" => admin_item_menu(world, client_id, "enchant.htm"),
        // Wipe the GM's own inventory (equipped included only for the `all` forms).
        "admin_destroy_all_items" | "admin_destroyallitems" => {
            admin_destroy_items(world, client_id, object_id, true)
        }
        "admin_destroy_items" | "admin_destroyitems" => {
            admin_destroy_items(world, client_id, object_id, false)
        }
        // Destroy part or all of one stack, by the item's object id.
        "admin_delete_item" => admin_delete_item(world, client_id, &args),
        "admin_use_item" => admin_use_item(world, client_id, &args),
        // Custom: destroy by item (template) id, on the target or a named player.
        "admin_delete_quest_item" => admin_delete_quest_item(world, client_id, object_id, &args),
        // Give an item to the targeted player.
        "admin_give_item_target" => admin_give_item_target(world, client_id, object_id, &args),
        // Give an item to every online player.
        "admin_give_item_to_all" => admin_give_item_to_all(world, client_id, &args),
        // Disconnect a player (named or targeted).
        "admin_kick" => admin_kick(world, client_id, &args),
        // Add/remove exp/sp to the targeted player (Java requires a target).
        "admin_add_exp_sp" => admin_add_exp_sp(world, client_id, object_id, &args),
        "admin_remove_exp_sp" => admin_remove_exp_sp(world, client_id, object_id, &args),
        "admin_add_exp_sp_to_character" => admin_add_exp_sp_menu(world, client_id, object_id),
        // Add N levels to / set the level of the targeted player (or self).
        "admin_add_level" => admin_change_level(world, client_id, object_id, &args, false),
        "admin_set_level" => admin_change_level(world, client_id, object_id, &args, true),
        // Broadcast a message to all online GMs.
        "admin_gmchat" => admin_gmchat(world, object_id, full, false),
        // Set a player's access level (persisted).
        "admin_changelvl" => admin_changelvl(world, client_id, object_id, &args),
        // Deactivate the caller's own GM access for this session.
        "admin_gm" => admin_gm(world, client_id, object_id),
        // Disconnect the targeted player.
        "admin_character_disconnect" => admin_character_disconnect(world, client_id, object_id),
        // `AdminPunishment`'s shortcuts: `//ban_char`, `//jail`, … each re-issue
        // `//punishment_add` / `//punishment_remove` with a fixed affect, type
        // and reason (Java `onCommand(String.format(…))`).
        "admin_ban_char" => admin_punish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::Ban,
            "Banned by admin",
        ),
        "admin_unban_char" => admin_unpunish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::Ban,
        ),
        "admin_ban_acc" => admin_punish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Account,
            PunishmentType::Ban,
            "Banned by admin",
        ),
        "admin_unban_acc" => admin_unpunish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Account,
            PunishmentType::Ban,
        ),
        "admin_ban_hwid" => admin_punish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Hwid,
            PunishmentType::Ban,
            "Banned by admin",
        ),
        "admin_unban_hwid" => admin_unpunish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Hwid,
            PunishmentType::Ban,
        ),
        "admin_ban_chat" => admin_punish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::ChatBan,
            "Chat banned by admin",
        ),
        "admin_unban_chat" => admin_unpunish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::ChatBan,
        ),
        "admin_jail" => admin_punish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::Jail,
            "Jailed by admin",
        ),
        "admin_unjail" => admin_unpunish_shortcut(
            world,
            client_id,
            object_id,
            full,
            PunishmentAffect::Character,
            PunishmentType::Jail,
        ),
        // Petitions (Java `AdminPetition`, G31 slice 3).
        "admin_view_petitions" => super::moderation::petition::send_pending_list(world, object_id),
        // Java parses `split(" ")[1]` once for all of them, -1 when absent.
        "admin_view_petition" => {
            super::moderation::petition::view_petition(world, object_id, petition_id(full));
        }
        "admin_accept_petition" => {
            super::moderation::petition::accept_petition(world, object_id, petition_id(full));
        }
        "admin_reject_petition" => {
            super::moderation::petition::reject_petition(world, object_id, petition_id(full));
        }
        "admin_reset_petitions" => super::moderation::petition::reset_petitions(world, object_id),
        // Login-ban relay + IP tools (Java `AdminEditChar`/login link, G31 slice 4).
        "admin_login_ban" => admin_login_ban(world, client_id, &args),
        "admin_login_unban" => admin_login_unban(world, client_id, &args),
        "admin_find_ip" => admin_find_ip(world, client_id, full),
        "admin_find_dualbox" => admin_find_dualbox(world, client_id, full, false),
        "admin_tracert" => admin_tracert(world, client_id, object_id, &args),
        "admin_snoop" => admin_snoop(world, client_id, object_id, full),
        "admin_hwid" | "admin_hwinfo" => admin_hwid(world, client_id, object_id),
        // Repair a broken offline character (Java `AdminRepairChar`, G33).
        "admin_repair" | "admin_restore" => admin_repair_char(world, client_id, &args),
        // Broadcast a message to every online player.
        "admin_announce" | "admin_announce_crit" | "admin_announce_screen" => {
            announcements::announce(world, client_id, object_id, &args, command)
        }
        "admin_announces" => announcements::announces(world, client_id, object_id, &args),
        // Spawn NPC(s) at the anchor (target or GM).
        "admin_spawn" | "admin_spawn_monster" | "admin_spawn_once" => admin_spawn(
            world,
            client_id,
            object_id,
            &args,
            command != "admin_spawn_once",
        ),
        // Every NPC template in the GM misc room.
        "admin_spawn_misc" | "admin_spawnmisc" => {
            spawn::admin_spawn_misc(world, client_id, object_id)
        }
        // Spawn one NPC at explicit coordinates.
        "admin_spawnat" => admin_spawnat(world, client_id, object_id, &args),
        // Spawn/NPC HTML menus.
        "admin_show_spawns" | "admin_show_npcs" | "admin_spawn_debug_menu" => {
            admin_spawn_menu(world, client_id, command)
        }
        // "Spawn by Level" List buttons → Monster-type NPCs of that level.
        "admin_spawn_index" => admin_spawn_index(world, client_id, &args),
        // A–Z letter buttons → Folk-type NPCs whose name starts with the letter.
        "admin_npc_index" => admin_npc_index(world, client_id, &args),
        // PC-cafe loyalty points (target player or self) + the pccafe.htm menu.
        "admin_pccafepoints" => admin_pccafepoints(world, client_id, object_id, &args),
        // Prime (NCoin) points — account-scoped — + the primepoints.htm menu.
        "admin_primepoints" => admin_primepoints(world, client_id, object_id, &args),
        // Premium account management (menu + add/info/remove by account name).
        "admin_premium_menu"
        | "admin_premium_add1"
        | "admin_premium_add2"
        | "admin_premium_add3"
        | "admin_premium_info"
        | "admin_premium_remove" => admin_premium(world, client_id, object_id, command, &args),
        // Spawn-line inspection + teleport-to-index (`goSpawn`/`goPosition`).
        "admin_list_spawns" => admin_list_spawns(world, client_id, object_id, &args, false),
        "admin_list_positions" => admin_list_spawns(world, client_id, object_id, &args, true),
        "admin_top_spawn_count" | "admin_topspawncount" => {
            admin_top_spawn_count(world, client_id, &args)
        }
        "admin_spawn_debug_print" | "admin_spawn_debug_print_menu" => {
            admin_spawn_debug_print(world, client_id, object_id, command, &args)
        }
        // List NPCs visible from the GM.
        "admin_scan" => admin_scan(world, client_id, object_id, &args),
        // Delete an NPC by object id (the scan list's Delete links).
        "admin_deletenpcbyobjectid" => admin_delete_npc_by_object_id(world, client_id, &args),
        // Create item / one-off spawn by combined id.
        "admin_summon" => admin_summon(world, client_id, object_id, &args),
        // Despawn the targeted NPC, or every NPC within a range; a territory
        // spawn takes its whole group.
        "admin_delete" => admin_delete(world, client_id, object_id, &args),
        "admin_delete_group" => admin_delete_group(world, client_id, object_id),
        "admin_circlespawn" => admin_circlespawn(world, client_id, object_id, &args),
        // Target a player by name.
        "admin_target" => admin_target(world, client_id, object_id, full),
        // Invulnerability / undying toggles (self or targeted player).
        "admin_invul" => toggle_flag(world, client_id, object_id, GmFlag::Invul),
        "admin_setinvul" => toggle_flag_on_target(world, client_id, object_id, GmFlag::Invul),
        "admin_undying" => toggle_flag(world, client_id, object_id, GmFlag::Undying),
        "admin_setundying" => toggle_flag_on_target(world, client_id, object_id, GmFlag::Undying),
        // Toggle the GM's visibility to other players.
        "admin_hide" => admin_hide(world, client_id, object_id, &args),
        // Toggle an abnormal visual effect on the target (or a radius).
        "admin_ave_abnormal" => admin_ave_abnormal(world, client_id, object_id, &args),
        // Toggle message-refusal (chat block) mode.
        "admin_silence" => admin_silence(world, client_id, object_id),
        // Grant / remove a skill on the targeted player (or self).
        "admin_add_skill" => admin_add_skill(world, client_id, object_id, &args),
        "admin_remove_skill" => admin_remove_skill(world, client_id, object_id, &args),
        // Add a skill to the GM themselves.
        "admin_setskill" => admin_setskill(world, client_id, object_id, &args),
        // Grant / strip / reset / copy a player's whole skill set.
        "admin_give_all_skills" => admin_give_all_skills(world, client_id, object_id, false),
        "admin_give_all_skills_fs" => admin_give_all_skills(world, client_id, object_id, true),
        "admin_give_clan_skills" => admin_give_clan_skills(world, client_id, object_id, false),
        "admin_give_all_clan_skills" => admin_give_clan_skills(world, client_id, object_id, true),
        "admin_remove_all_skills" => admin_remove_all_skills(world, client_id, object_id),
        "admin_reset_skills" => admin_reset_skills(world, client_id, object_id),
        "admin_get_skills" => admin_get_skills(world, client_id, object_id),
        // Cast a skill's effects onto the current target (or self).
        "admin_cast" | "admin_castnow" => admin_cast(world, client_id, object_id, command, &args),
        // `//show_skills` opens the target's char-skills window (Java
        // `showMainPage` → `charskills.htm`), not the skill catalog.
        "admin_show_skills" => show_char_skills(world, client_id, object_id),
        // Skill catalog HTML menus (browse skills to add).
        "admin_skill_list"
        | "admin_skill_index"
        | "admin_remove_skills"
        | "admin_skill_race"
        | "admin_skill_class"
        | "admin_skill_add_list" => admin_skill_menu(world, client_id, command, &args),
        // Per-slot attributes (`AdminElement`): //setl<slot> <element> <0..450>.
        "admin_setlh" => admin_set_element(world, client_id, object_id, PaperdollSlot::Head, &args),
        "admin_setlc" => {
            admin_set_element(world, client_id, object_id, PaperdollSlot::Chest, &args)
        }
        "admin_setlg" => {
            admin_set_element(world, client_id, object_id, PaperdollSlot::Gloves, &args)
        }
        "admin_setll" => admin_set_element(world, client_id, object_id, PaperdollSlot::Legs, &args),
        "admin_setlb" => admin_set_element(world, client_id, object_id, PaperdollSlot::Feet, &args),
        "admin_setlw" => {
            admin_set_element(world, client_id, object_id, PaperdollSlot::RHand, &args)
        }
        "admin_setls" => {
            admin_set_element(world, client_id, object_id, PaperdollSlot::LHand, &args)
        }
        // Per-slot enchant (`AdminEnchant`): //set<slot> <0..127>.
        "admin_seteh" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::Head, &args),
        "admin_setec" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::Chest, &args)
        }
        "admin_seteg" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::Gloves, &args)
        }
        "admin_setel" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::Legs, &args),
        "admin_seteb" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::Feet, &args),
        "admin_setew" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::RHand, &args)
        }
        "admin_setes" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::LHand, &args)
        }
        "admin_setle" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::LEar, &args),
        "admin_setre" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::REar, &args),
        "admin_setlf" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::LFinger, &args)
        }
        "admin_setrf" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::RFinger, &args)
        }
        "admin_seten" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::Neck, &args),
        "admin_setun" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::Under, &args)
        }
        "admin_setba" => {
            admin_set_enchant(world, client_id, object_id, PaperdollSlot::Cloak, &args)
        }
        "admin_setbe" => admin_set_enchant(world, client_id, object_id, PaperdollSlot::Belt, &args),
        // Apply a skill's effects (buff) to the target.
        "admin_buff" => admin_buff(world, client_id, object_id, &args),
        // List the target's active buffs.
        "admin_getbuffs" => admin_getbuffs(world, client_id, object_id, &args),
        "admin_getbuffs_ps" => admin_getbuffs_ps(world, client_id, object_id, &args),
        "admin_viewskilleffects" => admin_viewskilleffects(world, client_id, &args, false),
        "admin_viewskilleffects_ps" => admin_viewskilleffects(world, client_id, &args, true),
        // Clear buffs in a radius / clear a player's skill reuse timers.
        "admin_areacancel" => admin_areacancel(world, client_id, object_id, &args),
        "admin_removereuse" => admin_removereuse(world, client_id, object_id, &args),
        // Remove one / all buffs from the target.
        "admin_stopbuff" => admin_stopbuff(world, client_id, &args),
        "admin_stopallbuffs" => admin_stopallbuffs(world, client_id, &args),
        // EditChar field setters (target player or self).
        "admin_setreputation" => admin_setreputation(world, client_id, object_id, &args),
        "admin_nokarma" => admin_nokarma(world, client_id, object_id),
        "admin_setfame" => admin_set_counter(world, client_id, object_id, Counter::Fame, &args),
        "admin_setpk" => admin_set_counter(world, client_id, object_id, Counter::Pk, &args),
        "admin_setpvp" => admin_set_counter(world, client_id, object_id, Counter::Pvp, &args),
        // Fill the targeted pet's food bar.
        "admin_fullfood" => admin_fullfood(world, client_id, object_id),
        "admin_settitle" => admin_set_title(world, client_id, object_id, full),
        "admin_setcolor" => admin_set_color(world, client_id, object_id, full, false),
        "admin_settcolor" => admin_set_color(world, client_id, object_id, full, true),
        "admin_setsex" => admin_set_sex(world, object_id),
        "admin_set_hp" => set_vital(world, client_id, object_id, Vital::Hp, &args),
        "admin_set_mp" => set_vital(world, client_id, object_id, Vital::Mp, &args),
        "admin_set_cp" => set_vital(world, client_id, object_id, Vital::Cp, &args),
        "admin_setclass" => admin_setclass(world, client_id, object_id, &args),
        "admin_setsubclass" => admin_setsubclass(world, client_id, object_id, &args),
        "admin_changesubclass" => admin_changesubclass(world, client_id, object_id, &args),

        // AdminEditChar breadth — info/search, rename, party, pvp-flag, clan penalty.
        "admin_current_player" => admin_character_info(world, client_id, object_id, &args, true),
        "admin_character_info" => admin_character_info(world, client_id, object_id, &args, false),
        "admin_character_list" => admin_character_list(world, client_id, 0),
        "admin_show_characters" => admin_show_characters(world, client_id, full),
        "admin_find_character" => admin_find_character(world, client_id, object_id, full),
        "admin_find_account" => admin_find_account(world, client_id, full),
        "admin_edit_character" => admin_edit_character(world, client_id, object_id, &args),
        "admin_changename" => admin_changename(world, client_id, object_id, full),
        "admin_set_pvp_flag" => admin_set_pvp_flag(world, client_id, object_id),
        "admin_partyinfo" => admin_partyinfo(world, client_id, object_id, full),
        "admin_remove_clan_penalty" => admin_remove_clan_penalty(world, client_id, &args),
        "admin_setparam" => admin_setparam(world, client_id, object_id, &args, true),
        "admin_unsetparam" => admin_setparam(world, client_id, object_id, &args, false),

        // --- AdminAdmin / GM utility & comms (B5) ---
        "admin_gmliston" => admin_gmlist(world, client_id, true),
        "admin_gmlistoff" => admin_gmlist(world, client_id, false),
        // Java `//gmon` is intentionally empty.
        "admin_gmon" => {}
        "admin_diet" => admin_diet(world, client_id, object_id, &args),
        "admin_worldchat" => admin_worldchat(world, client_id, object_id, &args),
        "admin_online" => admin_online(world, client_id),
        // `AdminFakePlayers` (registered whatever `EnableFakePlayers` says).
        "admin_fakechat" => admin_fakechat(world, client_id, full),
        "admin_targetsay" => admin_targetsay(world, client_id, object_id, full),
        "admin_msg" => admin_msg(world, client_id, full),
        "admin_msgx" => admin_msgx(world, client_id, full),
        "admin_html" => admin_html(world, client_id, &args),
        "admin_loadhtml" => admin_loadhtml(world, client_id, &args),
        "admin_showdoors" => debug_draw::admin_showdoors(world, client_id, object_id, full),
        "admin_debug" => admin_debug(world, client_id, object_id, &args),
        // `AdminAdmin`'s live-rates panel and its setter.
        "admin_config_server" => admin_config_server(world, client_id),
        "admin_setconfig" => admin_setconfig(world, client_id, &args),
        // `AdminAdmin` lists these, but its `onCommand` has no branch for
        // them (only `startsWith("admin_set")`-free tests): Java does nothing.
        "admin_set" | "admin_set_mod" => {}
        "admin_checkolympiad" => admin_checkolympiad(world, client_id),
        // `AdminTest`'s `//skill_test <id>` — play a skill's animation.
        "admin_skill_test" => admin_skill_test(world, client_id, object_id, &args),
        // `AdminLogin`'s Server Management Menu — the page the `//server_*`
        // buttons sit on.
        "admin_server_login" => admin_server_login(world, client_id),
        // `AdminSpawn`'s per-instance NPC listing.
        "admin_instance_spawns" => admin_instance_spawns(world, client_id, &args),
        // `AdminInstanceZone` — the per-character reuse view and its clear.
        "admin_instancezone" => admin_instancezone(world, client_id, object_id, &args),
        "admin_instancezone_clear" => admin_instancezone_clear(world, client_id, object_id, &args),
        "admin_kick_non_gm" => admin_kick_non_gm(world, client_id),
        "admin_gmchat_menu" => {
            admin_gmchat(world, object_id, full, true);
            show_admin_html(world, client_id, "gm_menu.htm");
        }
        // --- `AdminMenu`: the character-management panel and its buttons ---
        "admin_char_manage" => admin_char_manage(world, client_id),
        "admin_goto_char_menu" => admin_goto_char_menu(world, client_id, object_id, full),
        "admin_goto" => admin_goto(world, client_id, object_id, &args),
        "admin_help" => menu::show_admin_html(world, client_id, "help.htm"),
        "admin_commands" => menu::admin_commands(world, client_id, &args),
        "admin_instancezones" => menu::admin_instancezones(world, client_id, &args),
        "admin_augment" => admin_augment(world, client_id, object_id, &args),
        "admin_fight_calculator" | "admin_fight_calculator_show" | "admin_fcs" => {
            fight_calculator::admin_fight_calculator(world, client_id, object_id, command, &args)
        }
        "admin_olympiad_game"
        | "admin_addolypoints"
        | "admin_removeolypoints"
        | "admin_setolypoints" => {
            olympiad::admin_olympiad(world, client_id, object_id, command, &args)
        }
        "admin_zone_build"
        | "admin_zone_build_save"
        | "admin_zone_build_delete"
        | "admin_zone_build_toggle"
        | "admin_zone_build_clear" => {
            zone_build::admin_zone_build(world, client_id, object_id, command, &args)
        }
        "admin_region"
        | "admin_regions"
        | "admin_show_region"
        | "admin_show_regions"
        | "admin_showregion"
        | "admin_showregions"
        | "admin_region_clear"
        | "admin_regions_clear"
        | "admin_regionclear"
        | "admin_regionsclear" => debug_draw::admin_regions(world, client_id, object_id, command),
        "admin_cam" | "admin_camex" | "admin_cam3" => {
            admin_camera(world, client_id, object_id, command, &args)
        }
        "admin_recall_char_menu" => admin_recall_char_menu(world, client_id, object_id, full),
        "admin_recall_party_menu" => admin_recall_party_menu(world, client_id, object_id, full),
        "admin_recall_clan_menu" => admin_recall_clan_menu(world, client_id, object_id, full),
        "admin_kick_menu" => admin_kick_menu(world, client_id, &args),
        "admin_kill_menu" => admin_kill_menu(world, client_id, object_id, full),
        "admin_teleport_character_to_menu" => {
            admin_teleport_character_to_menu(world, client_id, full)
        }

        // --- AdminDoorControl / AdminZone / AdminShop / AdminClan (B6) ---
        "admin_open" => admin_door(world, client_id, object_id, true, false, &args),
        "admin_close" => admin_door(world, client_id, object_id, false, false, &args),
        "admin_openall" => admin_door(world, client_id, object_id, true, true, &args),
        "admin_closeall" => admin_door(world, client_id, object_id, false, true, &args),
        "admin_addfence"
        | "admin_setfencestate"
        | "admin_removefence"
        | "admin_listfence"
        | "admin_gofence" => fences::admin_fence(world, client_id, object_id, command, &args),
        "admin_zone_check" => admin_zone_check(world, client_id, object_id),
        "admin_zone_visual" => admin_zone_visual(world, client_id, object_id, &args),
        "admin_zone_visual_clear" => admin_zone_visual_clear(world, client_id, object_id),
        "admin_buy" => admin_buy(world, client_id, object_id, &args),
        "admin_gmshop" => show_admin_html(world, client_id, "gmshops.htm"),
        "admin_multisell" => admin_multisell(world, client_id, object_id, &args, false),
        "admin_exc_multisell" => admin_multisell(world, client_id, object_id, &args, true),
        "admin_clan_info" => admin_clan_info(world, client_id, object_id, &args),
        // AdminPledge — the Game panel's "Clan Related" buttons (create / info /
        // setlevel / dismiss / rep), plus AdminClan's pending-leader listing.
        "admin_pledge" => admin_pledge(world, client_id, object_id, &args),
        "admin_clan_show_pending" => admin_clan_show_pending(world, client_id),
        "admin_clan_force_pending" => admin_clan_force_pending(world, client_id, &args),
        // AdminGrandBoss — the Game panel's "Grand Boss Info" button, and the
        // per-boss pages' skip/respawn/minions/abort buttons.
        "admin_grandboss" => admin_grandboss(world, client_id, &args),
        "admin_gracia_seeds" | "admin_kill_tiat" | "admin_set_sodstate" => {
            (world.script_hooks.admin_gracia_seeds)(world, client_id, command, &args);
        }
        "admin_grandboss_skip"
        | "admin_grandboss_respawn"
        | "admin_grandboss_minions"
        | "admin_grandboss_abort" => admin_grandboss_action(world, client_id, command, &args),
        // AdminCursedWeapons — the Game panel's "Cursed Weapons" buttons.
        "admin_cw_info" => admin_cw_info(world, client_id),
        "admin_cw_info_menu" => admin_cw_info_menu(world, client_id),
        "admin_cw_reload" => admin_cw_reload(world),
        "admin_cw_add" => admin_cw_add(world, client_id, object_id, &args),
        "admin_cw_remove" => admin_cw_remove(world, client_id, &args),
        "admin_cw_goto" => admin_cw_goto(world, client_id, object_id, &args),
        // AdminAdmin hero commands — the Game panel's "Set Hero" / "Give
        // unclaimed Hero" buttons.
        "admin_sethero" => admin_sethero(world, client_id, object_id),
        "admin_setnoble" => admin_setnoble(world, client_id, object_id),
        "admin_givehero" => admin_givehero(world, client_id, object_id),
        // AdminCastle — the Game panel's "Castle" button (siege actions deferred).
        "admin_castlemanage" => admin_castlemanage(world, client_id, object_id, &args),
        "admin_fortsiege"
        | "admin_add_fortattacker"
        | "admin_list_fortsiege_clans"
        | "admin_clear_fortsiege_list"
        | "admin_spawn_fortdoors"
        | "admin_endfortsiege"
        | "admin_startfortsiege"
        | "admin_setfort"
        | "admin_removefort" => {
            fort_siege::admin_fort_siege(world, client_id, object_id, command, &args)
        }
        // AdminVitality (player vitality points).
        "admin_set_vitality" => admin_vitality(world, client_id, object_id, "set", &args),
        "admin_full_vitality" => admin_vitality(world, client_id, object_id, "full", &args),
        "admin_empty_vitality" => admin_vitality(world, client_id, object_id, "empty", &args),
        "admin_get_vitality" => admin_vitality(world, client_id, object_id, "get", &args),
        // AdminGeodata read-only queries.
        "admin_geo_pos" | "admin_geo_spawn_pos" => admin_geo_pos(world, client_id, object_id),
        "admin_geo_can_move" => admin_geo_can_see(world, client_id, object_id, true),
        "admin_geo_can_see" => admin_geo_can_see(world, client_id, object_id, false),
        // AdminGeodata editor: tile/cell info, NSWE editing, the cell panels
        // and the region export. The `//en`/`//dn`/… aliases are the panel's
        // own buttons — they carry `<geoX> <geoY>` and re-open it on the edited
        // cell, which is Java's `!actualCommand.contains("geo")` branch.
        "admin_geomap" => admin_geomap(world, client_id, object_id),
        "admin_geocell" => admin_geocell(world, client_id, object_id),
        "admin_geoenablenorth" | "admin_en" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_NORTH,
            true,
            &args,
            command == "admin_en",
        ),
        "admin_geoenablesouth" | "admin_es" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_SOUTH,
            true,
            &args,
            command == "admin_es",
        ),
        "admin_geoenableeast" | "admin_ee" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_EAST,
            true,
            &args,
            command == "admin_ee",
        ),
        "admin_geoenablewest" | "admin_ew" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_WEST,
            true,
            &args,
            command == "admin_ew",
        ),
        "admin_geodisablenorth" | "admin_dn" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_NORTH,
            false,
            &args,
            command == "admin_dn",
        ),
        "admin_geodisablesouth" | "admin_ds" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_SOUTH,
            false,
            &args,
            command == "admin_ds",
        ),
        "admin_geodisableeast" | "admin_de" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_EAST,
            false,
            &args,
            command == "admin_de",
        ),
        "admin_geodisablewest" | "admin_dw" => geo_editor::admin_geo_nswe(
            world,
            client_id,
            object_id,
            crate::geo::NSWE_WEST,
            false,
            &args,
            command == "admin_dw",
        ),
        "admin_forge" => pforge::admin_forge(world, client_id),
        "admin_forge_values" => pforge::admin_forge_values(world, client_id, &args),
        "admin_forge_send" => pforge::admin_forge_send(world, client_id, object_id, &args),
        "admin_geomap_missing_htmls" => {
            missing_htmls::admin_geomap_missing_htmls(world, client_id, object_id)
        }
        "admin_world_missing_htmls" => missing_htmls::admin_world_missing_htmls(world, client_id),
        "admin_next_missing_html" => {
            missing_htmls::admin_next_missing_html(world, client_id, object_id)
        }
        "admin_geosave" => geo_editor::admin_geosave(world, client_id, object_id),
        "admin_geosaveall" => geo_editor::admin_geosaveall(world, client_id),
        "admin_geogrid" => debug_draw::admin_geogrid(world, client_id, object_id, &args),
        "admin_geoedit" => geo_editor::admin_geoedit(world, client_id, object_id),
        "admin_ge" => geo_editor::admin_ge(world, client_id, object_id, &args),
        // AdminPathNode.
        "admin_path_find" => admin_path_find(world, client_id, object_id),

        "admin_social" | "admin_social_menu" => admin_social(world, client_id, object_id, &args),
        // Java's branch is `startsWith("admin_effect")`, so the Effects
        // panel's "Effect" button (`admin_effect_menu $qbox`) runs the same
        // MagicSkillUse; the `_menu` tail only adds the re-served panel below.
        "admin_effect" | "admin_npc_use_skill" | "admin_effect_menu" => {
            admin_effect(world, client_id, object_id, &args)
        }
        "admin_earthquake" | "admin_earthquake_menu" => {
            admin_earthquake(world, client_id, object_id, &args)
        }
        "admin_atmosphere" | "admin_atmosphere_menu" => admin_atmosphere(world, client_id, &args),
        "admin_play_sound" => admin_play_sound(world, client_id, object_id, full),
        // AdminEffects' G19 tail (see effects.rs).
        "admin_setteam" => admin_setteam(world, client_id, object_id, &args, false),
        "admin_setteam_close" => admin_setteam(world, client_id, object_id, &args, true),
        "admin_clearteams" => admin_clearteams(world, object_id),
        "admin_settargetable" => admin_settargetable(world, object_id),
        "admin_para" | "admin_para_menu" => admin_para(world, object_id, &args, true, false),
        "admin_unpara" | "admin_unpara_menu" => admin_para(world, object_id, &args, false, false),
        "admin_para_all" | "admin_para_all_menu" => admin_para(world, object_id, &args, true, true),
        "admin_unpara_all" | "admin_unpara_all_menu" => {
            admin_para(world, object_id, &args, false, true)
        }
        "admin_bighead" => admin_bighead(world, object_id, true),
        "admin_shrinkhead" => admin_bighead(world, object_id, false),
        "admin_playmovie" => admin_playmovie(world, client_id, &args),
        "admin_event_trigger" => admin_event_trigger(world, client_id, object_id, &args),
        "admin_set_displayeffect" | "admin_set_displayeffect_menu" => {
            admin_set_displayeffect(world, client_id, object_id, &args)
        }
        // `AdminEffects`' invisibility family: `//invis` *sets* hidden,
        // `//vis` *sets* visible (never toggles), `//setinvis` toggles the
        // targeted player, and the gm_menu "Invis" button toggles + re-serves
        // the panel.
        "admin_invis" | "admin_invisible" => set_hidden(world, client_id, object_id, true),
        "admin_vis" | "admin_visible" => set_hidden(world, client_id, object_id, false),
        "admin_setinvis" => admin_setinvis(world, client_id, object_id),
        // `AdminEditChar` pet/summon subcommands + `//rec` (category-4 sweep).
        "admin_rec" => admin_rec(world, client_id, object_id, &args),
        "admin_unsummon" => admin_unsummon(world, client_id, object_id),
        "admin_summon_info" => admin_summon_info(world, client_id, object_id),
        "admin_summon_setlvl" => admin_summon_setlvl(world, client_id, object_id, &args),
        "admin_show_pet_inv" => admin_show_pet_inv(world, client_id, object_id, &args),
        // Strict: Java narrows by IP + tracert pack; no per-client tracert is
        // recorded in this port, so it groups by IP (round 18 Left).
        "admin_strict_find_dualbox" => admin_find_dualbox(world, client_id, full, true),
        // `AdminPunishment` console + `AdminMenu` ban wrappers + `//force_peti`.
        "admin_punishment" => admin_punishment(world, client_id, object_id, full),
        "admin_punishment_add" => admin_punishment_add(world, client_id, object_id, full),
        "admin_punishment_remove" => admin_punishment_remove(world, client_id, object_id, full),
        "admin_ban_menu" => admin_ban_menu(world, client_id, full, false),
        "admin_unban_menu" => admin_ban_menu(world, client_id, full, true),
        // Category-4 sweep: spawns / clans / panels.
        // Server control (`AdminShutdown` / `AdminLogin`).
        "admin_server_shutdown" => admin_server_shutdown(world, client_id, object_id, full, false),
        "admin_server_restart" => admin_server_shutdown(world, client_id, object_id, full, true),
        "admin_server_abort" => admin_server_abort(world, object_id),
        // Java tests `command.equals` for these two.
        "admin_server_gm_only" | "admin_server_all" if args.is_empty() => {
            admin_server_gm_only(world, client_id, command == "admin_server_gm_only")
        }
        "admin_server_gm_only" | "admin_server_all" => {}
        "admin_server_max_player" => admin_server_max_player(world, client_id, &args),
        "admin_server_list_type" => admin_server_list_type(world, client_id, &args),
        "admin_server_list_age" => admin_server_list_age(world, client_id, &args),
        // Olympiad manual controls (`AdminAdmin`).
        "admin_endolympiad" => {
            super::olympiad::handle_olympiad_end(world);
            send_message(world, client_id, "Heroes formed.");
        }
        "admin_saveolymp" => {
            super::olympiad::save_all(world);
            // Java's lower-case "olympiad".
            send_message(world, client_id, "olympiad system saved.");
        }
        // Java `settruehero` is NOT a synonym for `sethero`: it toggles
        // `Player._trueHero`, a separate flag with its own `100 : 0` byte in
        // both CharInfo and UserInfo (`isTrueHero()`), and touches neither the
        // hero skill tree nor the `isHero()` glow byte.
        "admin_settruehero" => admin_settruehero(world, client_id, object_id),
        // Quest admin. Two *different* Java handlers, aliased here until the
        // shift-click NPC window's `Quests` button exposed the difference:
        // `AdminShowQuests`' `//charquestmenu` edits a **player's** quest
        // states, `AdminQuest`'s `//show_quests` lists the scripts registered
        // on the current **target**.
        "admin_charquestmenu" => admin_charquestmenu(world, client_id, object_id, &args),
        "admin_show_quests" => admin_show_quests(world, client_id, object_id),
        "admin_setcharquest" => admin_setcharquest(world, client_id, object_id, &args),
        // Tail polish: tradeoff / cond overrides / quest info / clan halls /
        // reload / gm-buff switch.
        "admin_tradeoff" => admin_tradeoff(world, client_id, object_id, full),
        "admin_quest_info" => admin_quest_info(world, client_id, &args),
        "admin_clanhall" => clan_hall::admin_clanhall(world, client_id, object_id, full),
        "admin_reload" => admin_reload(world, client_id, object_id, &args),
        "admin_switch_gm_buffs" => admin_switch_gm_buffs(world, client_id, object_id),

        "admin_spawnnight" => admin_spawn_phase(world, client_id, true),
        "admin_spawnday" => admin_spawn_phase(world, client_id, false),
        "admin_unspawnall" => admin_unspawnall(world),
        "admin_respawnall" => admin_respawnall(world),
        "admin_spawn_reload" => admin_spawn_reload(world),
        "admin_clan_changeleader" => admin_clan_changeleader(world, client_id, object_id, &args),
        "admin_add_clan_skill" => admin_add_clan_skill(world, client_id, object_id, &args),
        "admin_play_sounds" => admin_play_sounds(world, client_id, &args),
        "admin_bbs" => admin_bbs(world, client_id, object_id),
        "admin_viewblockedeffects" => admin_viewblockedeffects(world, client_id, &args),

        // J, fixed: Java's `command.substring(15)` keeps the "i " of
        // "admin_force_peti " in the text, and a bare command submits "i".
        // The text is what follows the command; no text is the usage line.
        "admin_force_peti" => {
            let text = full.get(17..).unwrap_or("").to_string();
            match target::current_player(world, object_id) {
                None => helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::THAT_IS_AN_INCORRECT_TARGET,
                ),
                _ if text.is_empty() => send_message(world, client_id, "Usage: //force_peti text"),
                Some(target) => {
                    super::moderation::petition::force_petition(world, object_id, target, &text);
                }
            }
        }

        "admin_invis_menu" => admin_invis_menu(world, client_id, object_id),
        _ => return false,
    }
    show_effects_main_page(world, client_id, command);
    true
}

/// The `AdminEffects` commands carrying the `_menu` suffix — the ones the
/// Effects panel's buttons fire. Java ends its handler with
/// `if (command.contains("menu")) showMainPage(activeChar, command);`, but that
/// tail belongs to `AdminEffects` alone; the port has a single dispatcher for
/// every handler, so the set is spelled out instead of matched on the
/// substring (`//invis_menu` re-serves `gm_menu.htm` from its own branch and
/// must not be overwritten, and other handlers have `_menu` commands of their
/// own).
const EFFECTS_PANEL_MENU_COMMANDS: &[&str] = &[
    "admin_earthquake_menu",
    "admin_para_menu",
    "admin_unpara_menu",
    "admin_para_all_menu",
    "admin_unpara_all_menu",
    "admin_effect_menu",
    "admin_social_menu",
    "admin_atmosphere_menu",
    "admin_set_displayeffect_menu",
];

/// Java `AdminEffects.showMainPage` — after an Effects-panel `*_menu` command
/// the panel is served again, so the GM keeps clicking instead of being left
/// staring at the world. Social gets its own sub-page (`social.htm`);
/// everything else returns to `effects_menu.htm`.
///
/// Without this the panel vanished on every button press, and "Social" never
/// opened its page at all.
fn show_effects_main_page(world: &mut World, client_id: u32, command: &str) {
    if !EFFECTS_PANEL_MENU_COMMANDS.contains(&command) {
        return;
    }
    let file = if command.contains("social") {
        "social.htm"
    } else {
        "effects_menu.htm"
    };
    show_admin_html(world, client_id, file);
}

/// EditChar target = the current target if it's a player, else the GM.
pub(super) fn target_player(world: &World, object_id: i32) -> i32 {
    target::current_player(world, object_id).unwrap_or(object_id)
}

// ---------------------------------------------------------------------------
// Quick box
//
// `data/html/admin/main_menu.htm` carries one text field, `qbox`, and its
// buttons paste it straight into the bypass (`admin_list_spawns $qbox`). An
// empty box therefore reaches a handler as no argument at all, which Java
// answers with a usage line. This port's convention instead reads the GM's
// current target as the missing argument: with something selected, a menu
// button pressed on an empty box means *that* object. The resolvers below are
// the one place that convention lives, so every admin command taking an npc or
// a character name behaves the same way.
// ---------------------------------------------------------------------------

/// Resolve an admin "Id/Name" token to an npc id. All-digit tokens are npc ids
/// (Java `monsterId.matches("[0-9]*")`); anything else is a name — `_` maps to
/// a space and lookup is case-insensitive (Java `getTemplateByName`). Returns
/// `None` when the id/name is unknown (Java's null-template → `spawns.htm`).
pub(super) fn resolve_npc_id(world: &World, token: &str) -> Option<i32> {
    if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
        let id = token.parse::<i32>().ok()?;
        return world.data.npc_data.get(id).map(|_| id);
    }
    world
        .data
        .npc_data
        .get_by_name(&token.replace('_', " "))
        .map(|t| t.id)
}

/// The npc a quick-box command acts on: the `<npcId|name>` the GM typed, or —
/// when they left the box empty — the npc they have targeted. An id or name no
/// template matches falls back the same way, so a typo with a target selected
/// still does something useful rather than nothing.
///
/// `words` is the id/name part of the command only — callers strip the trailing
/// count/tele-index arguments first.
pub(super) fn quick_box_npc_id(world: &World, object_id: i32, words: &[&str]) -> Option<i32> {
    let typed = words.join(" ");
    let typed = typed.trim();
    if !typed.is_empty()
        && let Some(id) = resolve_npc_id(world, typed)
    {
        return Some(id);
    }
    let target = target::current_npc(world, object_id)?;
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&target)
        .map(|npc| npc.npc_id)
}

/// The character a quick-box command acts on: the name the GM typed, or — when
/// they left the box empty — the name of the player they have targeted.
/// Lowercased, since every caller matches case-insensitively.
pub(super) fn quick_box_player_name(
    world: &World,
    object_id: i32,
    words: &[&str],
) -> Option<String> {
    let typed = words.join(" ");
    let typed = typed.trim();
    if !typed.is_empty() {
        return Some(typed.to_lowercase());
    }
    let target = target::current_player(world, object_id)?;
    world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.name.to_lowercase())
}

/// Java `target.getName()` for the GM-audit record, with Java's `"no-target"`
/// sentinel when nothing is selected. Players answer with their character name;
/// NPCs resolve through the template, since the object itself only carries the
/// template id.
fn target_display_name(world: &World, gm_object_id: i32) -> String {
    let Some(target_id) = target::current(world, gm_object_id) else {
        return "no-target".to_string();
    };
    maybe_object_name(world, target_id).unwrap_or(format!("object:{target_id}"))
}

/// `World.getPlayer(name)` — case-insensitive scan over in-game players.
pub(super) fn find_online_player(world: &World, name: &str) -> Option<i32> {
    world.clients.values().find_map(|cs| match cs {
        ClientSession::InGame(s) => {
            let oid = s.player_object_id();
            world
                .objects
                .get_component::<Player>(&oid)
                .filter(|p| p.name.eq_ignore_ascii_case(name))
                .map(|_| oid)
        }
        _ => None,
    })
}

/// Java `World.forEachVisibleObjectInRange(center, …, radius, …)`, narrowed to
/// the creature kinds the admin radius commands touch. Returns the object ids of
/// visible players and/or NPCs within `radius` (2D) of `center_oid`, excluding
/// `center_oid` itself. Visibility follows the knownlist (adjacent regions),
/// matching Java's iteration over the object's visible set.
pub(super) fn creatures_in_range(
    world: &World,
    center_oid: i32,
    radius: i32,
    include_players: bool,
    include_npcs: bool,
) -> Vec<i32> {
    use crate::model::components::space::Position;
    let Some(&center) = world.objects.get_component::<Position>(&center_oid) else {
        return Vec::new();
    };
    let r = radius as f64;
    let mut out = Vec::new();
    if include_players {
        for cs in world.clients.values() {
            if let ClientSession::InGame(s) = cs {
                let oid = s.player_object_id();
                if oid == center_oid {
                    continue;
                }
                if world
                    .objects
                    .get_component::<Position>(&oid)
                    .is_some_and(|p| p.distance_2d(&center) <= r)
                {
                    out.push(oid);
                }
            }
        }
    }
    if include_npcs && let Some(region) = region_cell_of(world, center_oid) {
        for oid in world.npcs_visible_from(region) {
            if world
                .objects
                .get_component::<Position>(&oid)
                .is_some_and(|p| p.distance_2d(&center) <= r)
            {
                out.push(oid);
            }
        }
    }
    out
}

/// `RequestGMCommand` (0x7E) — the GM client's "view player" panes, reached
/// from the shift-click menu rather than a `//command`.
///
/// Java gates it on `isGM() && getAccessLevel().allowAltG()`. On this dist the
/// second half never decides anything: only levels 70 and 100 are `isGM`, and
/// **both** also carry `allowAltg="true"` — the seven other `allowAltg` levels
/// are not GMs and fail the first half. The conjunction is kept because it is
/// Java's and because a datapack edit could separate them.
///
/// Command 6 (warehouse) is the only one that accepts a *clan* name as well as
/// a player name — Java's null check reads
/// `(player == null) && ((clan == null) || (_command != 6))`.
pub(crate) fn handle_request_gm_command(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(gm_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(gm) = world.objects.get_component::<Player>(&gm_oid) else {
        return;
    };
    if !gm.is_gm(&world.data) || !world.data.admin.access_level(gm.access_level).allow_alt_g {
        return;
    }
    let mut r = commons::network::PacketReader::new(body);
    let Some(target_name) = r.read_string() else {
        return;
    };
    let Some(command) = r.read_i32() else { return };

    let target = find_online_player(world, &target_name);
    let clan_id = world
        .clans
        .values()
        .find(|c| c.name.eq_ignore_ascii_case(&target_name))
        .map(|c| c.id);
    if target.is_none() && (clan_id.is_none() || command != 6) {
        return;
    }
    // Every pane names the player as `player.getName()`, not as the GM typed
    // it (the lookup ignores case).
    let target_name = target.map_or(target_name, |t| helpers::player_name_or_empty(world, t));

    match command {
        // Player status — the character sheet, plus the dye panel beside it.
        1 => {
            let Some(t) = target else { return };
            send_character_info(world, client_id, t);
            send_henna_info(world, client_id, t);
        }
        // Player clan.
        2 => {
            let Some(t) = target else { return };
            let Some(cid) = clans::clan_of(world, t) else {
                return;
            };
            let Some(clan) = world.clans.get(&cid) else {
                return;
            };
            let pkt = server_packets::gm_view_pledge_info(
                clan,
                crate::game_loop::clans::pledge_standing(world, clan.id),
                &target_name,
                &world.objects,
            );
            send_to_client(world, client_id, pkt);
        }
        // Player skills.
        3 => {
            let Some(t) = target else { return };
            send_skill_info(world, client_id, t, &target_name);
        }
        // Player quests.
        4 => {
            let Some(t) = target else { return };
            send_quest_info(world, client_id, t, &target_name);
        }
        // Player inventory — reuses the `//show_pet_inv` packet, which is the
        // same `GMViewItemList` Java sends here.
        5 => {
            let Some(t) = target else { return };
            let limit = crate::game_loop::stats::weight::inventory_limit(world, t);
            let Some(inv) = world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&t)
            else {
                return;
            };
            // `ItemInfo(Item)`'s available byte: the item's conditions on
            // its owner.
            let unavailable =
                crate::game_loop::items::conditions::owner_rows(world, t, inv.items());
            for send_type in [1, 2] {
                let pkt = crate::network::enter_world::gm_view_item_list(
                    send_type,
                    &target_name,
                    inv,
                    &world.data,
                    limit,
                    &unavailable,
                );
                send_to_client(world, client_id, pkt);
            }
            send_henna_info(world, client_id, t);
        }
        // Player (or clan) warehouse.
        6 => send_warehouse(world, client_id, target, clan_id, &target_name),
        _ => {}
    }
}

fn send_character_info(world: &mut World, client_id: u32, target: i32) {
    let Some(view) = crate::game_loop::character::player_info::player_view(world, target) else {
        return;
    };
    // Java's "High Five exp %": how far into the level the character is.
    let level = view.p.level;
    let (this_level, next_level) = (
        world.data.experience.exp_for_level(level),
        world.data.experience.exp_for_level(level + 1),
    );
    let span = next_level - this_level;
    // `(float) (exp - this) / (next - this)`: a float division, widened to
    // the double the packet writes.
    let exp_percent = if span > 0 {
        f64::from((view.p.exp - this_level) as f32 / span as f32)
    } else {
        0.0
    };
    let is_gm = view.p.is_gm(&world.data);
    let load = (
        crate::model::inventory::total_load(view.inventory, &world.data),
        crate::game_loop::stats::weight::max_load(world, target),
    );
    let slots = (
        crate::game_loop::items::open_slots(world, target).talisman,
        crate::game_loop::skills::effects::triggers::can_equip_cloak(world, target),
    );
    let pkt = server_packets::gm_view_character_info(&view, exp_percent, load, is_gm, slots);
    send_to_client(world, client_id, pkt);
}

fn send_henna_info(world: &mut World, client_id: u32, target: i32) {
    let Some(slots) = world
        .objects
        .get_component::<crate::model::components::skills::HennaSlots>(&target)
        .cloned()
    else {
        return;
    };
    let sums = world.data.hennas.stat_sums(&slots.0);
    let dyes: Vec<i32> = slots.dye_ids().collect();
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&target)
        .map_or(0, |p| p.class_id);
    let premium = slots.premium().map(|id| {
        let h = world.data.hennas.get(id);
        (
            id,
            h.map_or(-1, |h| h.duration),
            h.is_some_and(|h| h.is_allowed_class(class_id)),
        )
    });
    let pkt = server_packets::gm_henna_info(
        server_packets::HENNA_STAT_ORDER.map(|s| sums.get(s) as i16),
        &dyes,
        premium,
    );
    send_to_client(world, client_id, pkt);
}

fn send_skill_info(world: &mut World, client_id: u32, target: i32, name: &str) {
    let Some(rows) = helpers::skill_list_rows(world, target) else {
        return;
    };
    let pkt = server_packets::gm_view_skill_info(name, &rows);
    send_to_client(world, client_id, pkt);
}

fn send_quest_info(world: &mut World, client_id: u32, target: i32, name: &str) {
    let Some(quests) = world
        .objects
        .get_component::<crate::model::components::social::Quests>(&target)
        .cloned()
    else {
        return;
    };
    // `getAllActiveQuests`: the started quests whose id is above 1.
    let registry = world.quests.clone();
    let mut rows: Vec<(i32, i32)> = quests
        .0
        .iter()
        .filter(|(_, state)| state.is_started())
        .filter_map(|(qname, state)| {
            registry
                .by_name(qname)
                .map(|s| (s.id(), state.cond()))
                .filter(|&(id, _)| id > 1)
        })
        .collect();
    rows.sort_unstable();
    let pkt = server_packets::gm_view_quest_info(name, &rows);
    send_to_client(world, client_id, pkt);
}

fn send_warehouse(
    world: &mut World,
    client_id: u32,
    target: Option<i32>,
    clan_id: Option<i32>,
    name: &str,
) {
    // A player's warehouse is named after the player and its rows test the
    // owner's conditions; a clan's is named after the clan leader
    // (`clan.getLeaderName()`).
    let (name, adena, items, unavailable) = match target {
        Some(t) => {
            let Some(wh) = world
                .objects
                .get_component::<crate::model::inventory::Warehouse>(&t)
            else {
                return;
            };
            let unavailable =
                crate::game_loop::items::conditions::owner_rows(world, t, wh.0.items());
            (
                name.to_string(),
                wh.0.adena(),
                wh.0.items().to_vec(),
                unavailable,
            )
        }
        None => {
            let Some(clan) = clan_id.and_then(|id| world.clans.get(&id)) else {
                return;
            };
            (
                clan.leader_name().to_string(),
                clan.warehouse.0.adena(),
                clan.warehouse.0.items().to_vec(),
                crate::network::enter_world::OwnerRows::default(),
            )
        }
    };
    for send_type in [1, 2] {
        let pkt = server_packets::gm_view_warehouse_withdraw_list(
            send_type,
            &name,
            adena,
            &items,
            &world.data,
            &unavailable,
        );
        send_to_client(world, client_id, pkt);
    }
}
