use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use network::server_packets::{self};

/// Runs after item links are published and the say filter. With one token the
/// command is the whole line after the dot, so `.online ` with a trailing space
/// names no command and is said aloud.
pub(crate) fn voiced_command(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    text: &str,
) -> bool {
    let Some(rest) = text.strip_prefix('.') else {
        return false;
    };
    let is_delim = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let tokens = text.split(is_delim).filter(|t| !t.is_empty()).count();
    let (command, params) = if tokens > 1 {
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

/// Returns whether a handler is registered for `command`, whatever it then did.
pub(crate) fn run_voiced(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    command: &str,
    params: Option<&str>,
) -> bool {
    match command {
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
        "offline"
            if world.cfg.offline_trade.enable_offline_command
                && world.cfg.offline_trade.any_enabled() =>
        {
            crate::game_loop::commerce::offline_trade::handle_voiced_offline(world, client_id);
            true
        }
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
        "changepassword" if world.cfg.custom_misc.allow_change_password => {
            handle_voiced_change_password(world, client_id, sender_oid, params);
            true
        }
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

const GOLDBAR_ITEM_ID: i32 = 3470;
const ADENA_ITEM_ID: i32 = 57;

/// With no params opens `mods/ChangePassword.htm`; otherwise takes current, new
/// and repeated password and sends them to the login server, which replies with
/// the outcome.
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
        .map_or_default(|p| p.name.clone());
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

/// The add must send its `InventoryUpdate`, or the client does not show the new
/// items.
fn bank_add(world: &mut World, player_oid: i32, item_id: i32, count: i64) {
    if let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    {
        inventory::send_inventory_update(world, player_oid, &changes);
    }
}
