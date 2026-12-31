use crate::game_loop::helpers::send_to_client;
use commons::number::ToNumber;
use tracing::{info, warn};

use crate::game_loop::session::{ClientSession, PendingSelect};
use crate::game_loop::world::World;
use data::model::char_data::CharData;
use network::client_packets as cp;
use network::server_packets;

/// Removes the character from the world if it is still there, then reads its
/// row afresh: the lobby's copy may be old, and entering with it would give
/// back what was traded or sold since. The DB thread runs commands in order, so
/// the read sees every save queued before it.
pub(crate) fn handle_character_select(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = cp::session::read_char_slot(body) else {
        return;
    };
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    if crate::game_loop::client::secondary_auth::gate_character_select(world, client_id) {
        return;
    }
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        return;
    };
    if s.state.pending_select.is_some() {
        return;
    }
    let Some(char_id) = s.char_at(slot).map(|c| c.object_id) else {
        return;
    };
    if world
        .objects
        .get_component::<data::model::Player>(&char_id)
        .is_some()
    {
        if crate::game_loop::commerce::offline_trade::is_offline_trader(world, char_id) {
            crate::game_loop::commerce::offline_trade::remove_trader(world, char_id);
        } else {
            crate::game_loop::events::tvt::on_player_logout(world, char_id);
            crate::game_loop::net::store_and_remove_player(world, char_id);
        }
    }
    request_character(world, client_id, char_id);
}

fn request_character(world: &mut World, client_id: u32, char_id: i32) {
    let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id) else {
        return;
    };
    s.state.select_requests = s.state.select_requests.wrapping_add(1);
    let request = s.state.select_requests;
    s.state.pending_select = Some(PendingSelect {
        request,
        char_id,
        outdated: false,
    });
    let _ = world.db.send(db::DbCommand::LoadSelectedCharacter {
        client_id,
        request,
        char_id,
    });
}

pub(crate) fn on_selected_character_loaded(
    world: &mut World,
    client_id: u32,
    request: u32,
    chr: Option<CharData>,
) {
    let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id) else {
        return;
    };
    let Some(pending) = s.state.pending_select.filter(|p| p.request == request) else {
        return;
    };
    s.state.pending_select = None;
    if pending.outdated {
        // Items were stored for the character since the read; entering without
        // them would wipe them with the next save.
        request_character(world, client_id, pending.char_id);
        return;
    }
    let account = s.account().to_string();
    let now = commons::util::now_millis();
    let chr = chr.filter(|c| {
        c.object_id == pending.char_id
            && c.account_name == account
            && !(c.delete_time > 0 && now > c.delete_time)
            && !world
                .objects
                .has_component::<data::model::Player>(&c.object_id)
    });
    let Some(chr) = chr else {
        warn!(
            "GameLoop: character {} of account {account:?} could not be loaded at select.",
            pending.char_id
        );
        let _ = world
            .db
            .send(db::DbCommand::LoadCharacters { client_id, account });
        return;
    };
    enter_with(world, client_id, chr);
}

fn enter_with(world: &mut World, client_id: u32, mut chr: CharData) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        return;
    };
    let account = s.account().to_string();
    let ip = s.conn.addr.ip().to_string();
    let hwid = world.hwids.get(&client_id).map(|h| h.mac_address.clone());
    if chr.access_level < 0
        || crate::game_loop::moderation::punishment::is_banned(
            world,
            chr.object_id,
            &account,
            &ip,
            hwid.as_deref(),
        )
    {
        info!(
            "GameLoop: refused banned character '{}' (account {account}) at select.",
            chr.name
        );
        if let Some(cs) = world.clients.remove(&client_id) {
            cs.send(server_packets::server_close());
        }
        return;
    }
    // The count is derived from the live session list, so a crashed client
    // cannot leak a slot.
    let max_per_ip = world.cfg.dualbox.max_players_per_ip;
    if max_per_ip > 0 && chr.access_level < 100 {
        let limit = max_per_ip + world.cfg.dualbox.whitelist.get(&ip).copied().unwrap_or(0);
        let in_game = world
            .clients
            .values()
            .filter(|cs| matches!(cs, ClientSession::InGame(_)))
            .filter(|cs| cs.addr().ip().to_string() == ip)
            .count();
        if in_game.to_i32() >= limit {
            let html = data::htm_cache::read_htm(format!(
                "{}data/html/mods/IPRestriction.htm",
                world.data.root
            ))
            .unwrap_or_else(|| {
                "<html><body>Maximum %max% connection(s) per IP address allowed.</body></html>"
                    .to_string()
            })
            .replace("%max%", &limit.to_string());
            send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
            return;
        }
    }
    if world.cfg.custom_misc.faction_system_enabled
        && (chr.faction == 1 || chr.faction == 2)
        && let Some((more, less)) =
            crate::game_loop::character::good_evil::balance_refuses(world, chr.faction == 1)
    {
        let html = data::htm_cache::read_htm(format!(
            "{}data/html/mods/Faction/ExceededOnlineLimit.htm",
            world.data.root
        ))
        .unwrap_or_default()
        .replace("%more%", &more)
        .replace("%less%", &less);
        send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
        return;
    }
    // Skills are filtered before the `Player` is built, so the corrected
    // passives are in the first `UserInfo`. Dropped shortcuts are removed from
    // the database by the next flush.
    filter_skills_on_select(world, &mut chr);
    crate::game_loop::character::subclass::clamp_restored(world, &mut chr.subclasses);
    crate::game_loop::items::unwear_hero_items_at_restore(world, &mut chr);
    snap_restored_z(world, &mut chr);
    let mut bundle = data::model::Player::from_char(&world.data, &chr);
    bundle.restore_reuses(&chr, world.tick, commons::util::now_millis());
    bundle.restore_item_reuses(&world.data, &chr, world.tick, commons::util::now_millis());
    bundle.restore_buffs(&chr);
    // A quest state for a quest this server does not have is always dropped
    // from the live state; `AutoDeleteInvalidQuestData` only decides whether
    // the row is deleted too.
    drop_invalid_quest_states(world, &mut bundle, chr.object_id);
    let selected = server_packets::char_selected(
        &bundle.view(),
        s.play_ok1(),
        data::model::game_time::game_time_minutes(),
    );

    if let Some(ClientSession::InLobby(s)) = world.clients.remove(&client_id) {
        let s = s.into_entering(bundle);
        let _ = world.db.send(db::DbCommand::UpdateOnlineStatus {
            char_id: chr.object_id,
            online: 1,
        });
        s.send(selected);
        info!(
            "GameLoop: client {client_id} selected character '{}'.",
            s.player().player.name
        );
        world
            .clients
            .insert(client_id, ClientSession::Entering(Box::new(s)));
        crate::game_loop::net::record_accounting(world, client_id, "logged_in", Some(&chr.name));
    }
}

pub(crate) fn drop_invalid_quest_states(
    world: &World,
    bundle: &mut data::model::PlayerData,
    char_id: i32,
) {
    let registry = world.quests.clone();
    let invalid: Vec<String> = bundle
        .quests
        .0
        .keys()
        .filter(|name| registry.by_name(name).is_none())
        .cloned()
        .collect();
    if invalid.is_empty() {
        return;
    }
    for name in &invalid {
        tracing::warn!("Unknown quest {name} for char {char_id}; dropping its state.");
        bundle.quests.0.remove(name);
    }
    if world.cfg.general.auto_delete_invalid_quest_data {
        let _ = world.db.send(db::DbCommand::DeleteQuestRows {
            char_id,
            quest_names: invalid,
        });
    }
}

/// Transform skills 3080–3259 keep their shortcuts.
pub(super) fn filter_skills_on_select(world: &World, chr: &mut data::model::char_data::CharData) {
    use data::model::shortcut::ShortcutType;
    if world.data.admin.is_gm(chr.access_level) {
        return;
    }
    let subs = chr.skill_enchants();
    let mut skills: rustc_hash::FxHashMap<i32, i32> =
        chr.skills.iter().map(|&(id, lvl, _)| (id, lvl)).collect();
    let changes = crate::game_loop::death::maybe_skill_remove_on_delevel(
        world,
        chr.object_id,
        chr.class_id,
        chr.level,
        &mut skills,
    );
    if changes.is_empty() {
        return;
    }
    // A downgraded skill loses its enchant: the sub-level belongs to the level
    // it was enchanted at.
    chr.skills = skills
        .into_iter()
        .map(|(id, lvl)| {
            let keep = chr
                .skills
                .iter()
                .any(|&(cid, clvl, _)| cid == id && clvl == lvl);
            (
                id,
                lvl,
                if keep {
                    subs.get(&id).copied().unwrap_or(0)
                } else {
                    0
                },
            )
        })
        .collect();
    for (skill_id, action) in changes {
        match action {
            Some(new_level) => {
                for sc in chr
                    .shortcuts
                    .iter_mut()
                    .filter(|sc| sc.kind == ShortcutType::Skill && sc.id == skill_id)
                {
                    sc.level = new_level;
                }
            }
            None if !(3080..=3259).contains(&skill_id) => {
                chr.shortcuts
                    .retain(|sc| !(sc.kind == ShortcutType::Skill && sc.id == skill_id));
            }
            None => {}
        }
    }
}

pub(crate) fn snap_restored_z(world: &World, chr: &mut data::model::char_data::CharData) {
    chr.z = world.geo.get_height(chr.x, chr.y, chr.z);
}
