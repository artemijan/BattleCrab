//! Voiced commands (`.command` lines in chat) and the change-password,
//! online and banking handlers they reach.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use network::server_packets::{self};

/// `ChatGeneral`'s voiced-command lookup, run on the line as `Say2` hands it
/// over — after the item links are published and the say filter has run.
/// Returns whether a command ran.
///
/// A `.`-prefixed line is a voiced command, not chat — the handler runs and
/// the text is never broadcast. Java's `MasterHandler` registers each handler
/// only when its `Custom/*.ini` flag is on, so an
/// unregistered command falls through to being *said*; the gates in
/// [`run_voiced`] keep that shape.
///
/// The split is `ChatGeneral`'s: with more than one `StringTokenizer` token
/// the command is the first token without its dot and the params are
/// everything after `command` and one delimiter; with one token the command is
/// the whole line after the dot (so `.online ` with a trailing space names no
/// command and is said aloud) and there are no params.
///
/// `.changepassword` (`voiced/ChangePassword`) needs `AllowChangePassword`,
/// which is `False` on this dist, so Java never registers it and the line is
/// said aloud — here too; with it on, the request goes to the login server,
/// which holds the credentials.
///
/// The `voice .<command> [params]` html bypass (`bypass/npc/VoiceCommand`)
/// splits on its own and calls [`run_voiced`] directly.
pub(crate) fn voiced_command(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    text: &str,
) -> bool {
    let Some(rest) = text.strip_prefix('.') else {
        return false;
    };
    // `StringTokenizer`'s default delimiters.
    let is_delim = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let tokens = text.split(is_delim).filter(|t| !t.is_empty()).count();
    let (command, params) = if tokens > 1 {
        // The first token starts at byte 0 (the dot), so it ends at the first
        // delimiter; `text.substring(command.length() + 2)` is everything past
        // that one delimiter.
        let end = rest.find(is_delim).unwrap_or(rest.len());
        let command = &rest[..end];
        let after = &rest[end..];
        let skip = after.chars().next().map_or(0, char::len_utf8);
        (command, Some(&after[skip..]))
    } else {
        (rest, None)
    };
    run_voiced(world, client_id, sender_oid, command, params)
}

/// `VoicedCommandHandler.getHandler(command)` + `onCommand(command, player,
/// params)`: the registration gates of `MasterHandler` and the handlers.
/// Returns whether a handler is registered for `command` (Java's `vcdUsed`;
/// the handler's own return value is ignored there).
pub(crate) fn run_voiced(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    command: &str,
    params: Option<&str>,
) -> bool {
    match command {
        // `voiced/ExperienceGain`, registered unconditionally.
        "expoff" | "expon" => {
            let off = command == "expoff";
            let was_off =
                crate::game_loop::helpers::player_var(world, sender_oid, "EXPOFF") == Some("true");
            if off != was_off {
                crate::game_loop::helpers::set_player_var(
                    world,
                    sender_oid,
                    "EXPOFF",
                    if off { "true" } else { "false" },
                );
                crate::game_loop::helpers::send_message(
                    world,
                    client_id,
                    if off {
                        "Experience gain is disabled."
                    } else {
                        "Experience gain is enabled."
                    },
                );
            }
            true
        }
        // `voiced/Offline`: registered with `EnableOfflineCommand` and either
        // offline mode on.
        "offline"
            if world.cfg.offline_trade.enable_offline_command
                && world.cfg.offline_trade.any_enabled() =>
        {
            crate::game_loop::commerce::offline_trade::handle_voiced_offline(world, client_id);
            true
        }
        // `handlers/voicedcommandhandlers/Premium` — the account panel.
        // Gated on the same `EnablePremiumSystem` Java gates it on, so with
        // the system off the line falls through and is said aloud.
        "premium" if world.cfg.premium.enabled => {
            crate::game_loop::admin::premium::show_premium_panel(world, client_id, sender_oid);
            true
        }
        "online" if world.cfg.custom_misc.online_command => {
            handle_voiced_online(world, client_id);
            true
        }
        "bank" | "deposit" | "withdraw" if world.cfg.banking.enabled => {
            handle_voiced_banking(world, client_id, sender_oid, command);
            true
        }
        "play" | "playskills" | "playitems" | "playpotion" if world.cfg.auto_play.enabled => {
            crate::game_loop::automation::play::handle_voiced(
                world, client_id, sender_oid, command, params,
            );
            true
        }
        "apon" | "apoff" | "potionon" | "potionoff" if world.cfg.auto_potions.enabled => {
            crate::game_loop::automation::potions::handle_voiced(
                world, client_id, sender_oid, command,
            );
            true
        }
        "sellbuff" | "sellbuffs" if world.cfg.sell_buffs.enabled => {
            crate::game_loop::commerce::sell_buffs::send_sell_menu(world, client_id, sender_oid);
            true
        }
        // `voiced/ChangePassword`, registered with `AllowChangePassword`.
        "changepassword" if world.cfg.custom_misc.allow_change_password => {
            handle_voiced_change_password(world, client_id, sender_oid, params);
            true
        }
        // `handlers/voicedcommandhandlers/ChatAdmin`.
        "banchat" | "chatban" | "unbanchat" | "chatunban"
            if world.cfg.chat_moderation.chat_admin =>
        {
            crate::game_loop::admin::moderation::voiced_chat_admin(
                world, client_id, sender_oid, command, params,
            );
            true
        }
        _ => false,
    }
}

/// Java's `Goldbar` item — what `.deposit` pays out and `.withdraw` consumes.
const GOLDBAR_ITEM_ID: i32 = 3470;
/// Adena.
const ADENA_ITEM_ID: i32 = 57;

/// `handlers/voicedcommandhandlers/Online` — `.online`, the player count.
/// Java's singular/plural split is verbatim; the count is every in-game
/// session, which includes an offline shop still standing (`World.getPlayers`
/// keeps them, and so does the port's `clients` map plus `offline_traders`).
/// `voiced/ChangePassword.onCommand`: no params opens
/// `mods/ChangePassword.htm`; otherwise the first three `StringTokenizer`
/// tokens are the current, new and repeated password, checked here and sent
/// to the login server (`sendChangePassword`), whose
/// `ChangePasswordResponse` carries the outcome line back.
fn handle_voiced_change_password(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    params: Option<&str>,
) {
    let Some(params) = params else {
        let html = data::htm_cache::read_htm(format!(
            "{}data/html/mods/ChangePassword.htm",
            world.data.root
        ))
        .unwrap_or_else(|| {
            "<html><body><br><br><center><font color=LEVEL>404:</font> File Not Found</center></body></html>"
                .to_string()
        });
        helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
        return;
    };
    let is_delim = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let mut tokens = params
        .split(is_delim)
        .map(commons::crypt::trim_credential)
        .filter(|t| !t.is_empty());
    let (Some(current), Some(new), Some(repeat)) = (tokens.next(), tokens.next(), tokens.next())
    else {
        helpers::send_message(
            world,
            client_id,
            "Invalid password data! You have to fill all boxes.",
        );
        return;
    };
    // `String.length()`: UTF-16 units.
    let len = new.encode_utf16().count();
    let refusal = if new != repeat {
        Some("The new password doesn't match with the repeated one!")
    } else if len < 3 {
        Some("The new password is shorter than 3 chars! Please try with a longer one.")
    } else if len > 30 {
        Some("The new password is longer than 30 chars! Please try with a shorter one.")
    } else {
        None
    };
    if let Some(line) = refusal {
        helpers::send_message(world, client_id, line);
        return;
    }
    let account = match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => s.account().to_string(),
        _ => return,
    };
    let character = world
        .objects
        .get_component::<data::model::Player>(&sender_oid)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let _ = world
        .login
        .link
        .send(network::loginlink::LoginLinkCommand::ChangePassword {
            account,
            character,
            old_password: current.to_string(),
            new_password: new.to_string(),
        });
}

fn handle_voiced_online(world: &World, client_id: u32) {
    let count = world
        .clients
        .values()
        .filter(|cs| matches!(cs, ClientSession::InGame(_)))
        .count()
        + world.offline_traders.len();
    let text = if count > 1 {
        format!("There are {count} players online!")
    } else {
        "There is 1 player online!".to_string()
    };
    helpers::send_message(world, client_id, &text);
}

/// `handlers/voicedcommandhandlers/Banking` — `.bank` explains the rate,
/// `.deposit` turns `BankingAdenaCount` adena into `BankingGoldbarCount`
/// goldbars, `.withdraw` reverses it. Java messages the shortfall rather than
/// refusing silently, and its `updateDatabase()` call is a no-op here: the port
/// is memory-first and the inventory flushes on the next autosave. The take is
/// `reduceAdena`/`destroyItemByItemId` with `sendMessage = false`: an
/// `InventoryUpdate` and no "disappeared" line.
fn handle_voiced_banking(world: &mut World, client_id: u32, player_oid: i32, command: &str) {
    let (adena, goldbars) = (world.cfg.banking.adena, world.cfg.banking.goldbars);
    match command {
        "bank" => {
            let text = format!(
                ".deposit ({adena} Adena = {goldbars} Goldbar) / \
                 .withdraw ({goldbars} Goldbar = {adena} Adena)"
            );
            helpers::send_message(world, client_id, &text);
        }
        "deposit" => {
            if inventory::count_of(world, player_oid, ADENA_ITEM_ID) < adena {
                let text = format!(
                    "You do not have enough Adena to convert to Goldbar(s), \
                     you need {adena} Adena."
                );
                helpers::send_message(world, client_id, &text);
                return;
            }
            if !inventory::take_items(world, client_id, player_oid, ADENA_ITEM_ID, adena) {
                return;
            }
            bank_add(world, player_oid, GOLDBAR_ITEM_ID, goldbars);
            let text =
                format!("Thank you, you now have {goldbars} Goldbar(s), and {adena} less adena.");
            helpers::send_message(world, client_id, &text);
        }
        "withdraw" => {
            if inventory::count_of(world, player_oid, GOLDBAR_ITEM_ID) < goldbars {
                let text = format!("You do not have any Goldbars to turn into {adena} Adena.");
                helpers::send_message(world, client_id, &text);
                return;
            }
            if !inventory::take_items(world, client_id, player_oid, GOLDBAR_ITEM_ID, goldbars) {
                return;
            }
            bank_add(world, player_oid, ADENA_ITEM_ID, adena);
            let text =
                format!("Thank you, you now have {adena} Adena, and {goldbars} less Goldbar(s).");
            helpers::send_message(world, client_id, &text);
        }
        _ => {}
    }
}

/// The banking add. J, fixed: Java adds through `getInventory().addItem`,
/// which sends no `InventoryUpdate`, so the client does not show the new
/// goldbars (or adena) until something else refreshes the bag; here the add
/// carries its update.
fn bank_add(world: &mut World, player_oid: i32, item_id: i32, count: i64) {
    if let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    {
        inventory::send_inventory_update(world, player_oid, changes);
    }
}
