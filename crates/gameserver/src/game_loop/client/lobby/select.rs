//! `CharacterSelect`: loading the chosen character and filtering what it
//! carries in before `EnterWorld`.

use crate::game_loop::helpers::send_to_client;
use commons::number::ToNumber;
use tracing::{info, warn};

use crate::game_loop::session::{ClientSession, PendingSelect};
use crate::game_loop::world::World;
use data::model::char_data::CharData;
use network::client_packets as cp;
use network::server_packets;

/// Port of `CharacterSelect.runImpl`, up to the read of the character: the
/// secondary password gate, the character out of the world if it is still
/// there, then its row asked for. [`on_selected_character_loaded`] goes on.
///
/// Java restores the `Player` from the database inside the packet
/// (`GameClient.load` → `Player.load`). The lobby's own copy is no substitute:
/// it is as old as the list, and a character that was still in the world then
/// — a disconnect waiting out its combat time, an offline shop — has been
/// saved since. Entering with the old copy gave back what had been traded or
/// sold in between. The DB thread runs its commands one by one in order, so
/// this read sees every save queued before it.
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
    // `SecondaryAuthData.isEnabled() && !getSecondaryAuth().isAuthed()` →
    // `openDialog()` instead of the select.
    if crate::game_loop::client::secondary_auth::gate_character_select(world, client_id) {
        return;
    }
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        return;
    };
    // One select at a time: the answer to the first is on its way.
    if s.state.pending_select.is_some() {
        return;
    }
    let Some(char_id) = s.char_at(slot).map(|c| c.object_id) else {
        return;
    };
    // "Disconnect offline trader": the character is still in the world — an
    // offline shop, or a disconnect still waiting out its combat time. Java
    // stores and removes it, then loads the character from the database.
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

/// Ask the DB thread for the character of a select.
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

/// The row a `CharacterSelect` asked for. An answer nobody waits for any more
/// (the client left, or deleted the character meanwhile) is dropped. A
/// character that cannot be loaded leaves the client at a freshly read list:
/// never in the world from the lobby's copy, and not waiting for a
/// `CharSelected` that will not come (Java's `load` returns null and the
/// packet just ends). One that is out of date by now is asked for again.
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
        // Items were stored for the character since. Entering without them
        // would wipe them with the next save.
        request_character(world, client_id, pending.char_id);
        return;
    }
    let account = s.account().to_string();
    let now = commons::util::now_millis();
    // A deletion timer that ran out purges the character at the next list.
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

/// The rest of `CharacterSelect.runImpl`: the gates, then build the chosen
/// character's `Player`, move to the entering state, and send `CharSelected`
/// (starts the loading screen; the client then sends `EnterWorld`).
fn enter_with(world: &mut World, client_id: u32, mut chr: CharData) {
    let Some(ClientSession::InLobby(s)) = world.clients.get(&client_id) else {
        return;
    };
    let account = s.account().to_string();
    let ip = s.conn.addr.ip().to_string();
    // Java `CharacterSelect`'s ban gate (G31): a BAN on the chosen char id /
    // account / IP / HWID, or a negative access level ("compatibility with
    // previous versions"), refuses entry with `close(ServerClose)`.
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
    // `Config.DUALBOX_CHECK_MAX_PLAYERS_PER_IP` (0 here: unlimited, so skipped) —
    // `AntiFeedManager.tryAddClient(GAME_ID, …)`: only so many characters from
    // one address may be *in game* at once. Java answers with
    // `html/mods/IPRestriction.htm` and returns, leaving the player at the
    // character list rather than closing the connection.
    //
    // Like the TvT cap, the count is derived from the live session list rather
    // than kept in a parallel counter — a crashed client cannot leak a slot.
    // Java runs it only below access level 100.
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
            // No recipient: this fires at character select, before the
            // player is in the world — Java's `getHtm(null, path)` case, so
            // no `GMDebugHtmlPaths` line either way.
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
    // `FACTION_SYSTEM_ENABLED && FACTION_BALANCE_ONLINE_PLAYERS` (off on the
    // dist): a character of the side with `BalancePlayerExceedLimit` more
    // players online stays at the list, with `ExceededOnlineLimit.htm`.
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
    // `ShortCuts.restoreMe`'s ITEM verification: `from_char` drops shortcuts
    // whose item left the inventory. Memory-first — the dropped shortcuts simply
    // aren't in the bundle, so the next flush's reconcile removes their rows; no
    // per-select DB delete.
    // Java `restoreCharData` → `checkPlayerSkills`: filter the DB-loaded skill
    // list against the character's level *before* building the `Player`, so
    // `from_char` folds the corrected passives (Spellcraft casting speed, etc.)
    // and the enter-world `UserInfo` is right the first time — no post-spawn
    // recompute. Panel shortcuts for changed skills are synced to match.
    filter_skills_on_select(world, &mut chr);
    crate::game_loop::character::subclass::clamp_restored(world, &mut chr.subclasses);
    crate::game_loop::items::unwear_hero_items_at_restore(world, &mut chr);
    snap_restored_z(world, &mut chr);
    let mut bundle = data::model::Player::from_char(&world.data, &chr);
    // Java `restoreEffects` (skill-reuse half): re-arm persisted cooldowns off
    // the current game tick before the bundle enters the world.
    bundle.restore_reuses(&chr, world.tick, commons::util::now_millis());
    // Java `restoreItemReuse`, run by the same `restore`.
    bundle.restore_item_reuses(&world.data, &chr, world.tick, commons::util::now_millis());
    // The buff half only rides along on the bundle here: a buff can't be applied
    // to a character that isn't in the world yet, so enter-world does it.
    bundle.restore_buffs(&chr);
    // Java `Quest.restoreQuestStates`' `q == null` branch: a `character_quests`
    // row naming a quest this server does not have is dropped from the live
    // state **whatever** `AutoDeleteInvalidQuestData` says — the key only
    // decides whether the row is also deleted.
    //
    // This runs here rather than in `from_char` because the quest registry is a
    // runtime object on `World`, not part of `GameData`; `from_char` sees only
    // the latter. Same split as the skill check's reporting half.
    drop_invalid_quest_states(world, &mut bundle, chr.object_id);
    let selected = server_packets::char_selected(
        &bundle.view(),
        s.play_ok1(),
        data::model::game_time::game_time_minutes(),
    );

    // Transition InLobby → Entering, holding the built Player bundle.
    if let Some(ClientSession::InLobby(s)) = world.clients.remove(&client_id) {
        let s = s.into_entering(bundle);
        // `cha.setOnlineStatus(true, true)`.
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
        // `LOGGER_ACCOUNTING.info("Logged in, " + client)`.
        crate::game_loop::net::record_accounting(world, client_id, "logged_in", Some(&chr.name));
    }
}

/// Drop quest states whose script is gone, and (under
/// `AutoDeleteInvalidQuestData`) delete their rows.
///
/// Java logs each one at `finer` and continues. The port keeps the same
/// two-step shape: the in-memory drop is unconditional, the DB delete is the
/// configured half. Before this, an unknown row rode in the live component and
/// went straight back out on the next flush, so a quest renamed between builds
/// left a `QuestState` that no code could reach and no restart could clear.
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

/// Run [`crate::game_loop::death::maybe_skill_remove_on_delevel`] over a just-selected
/// character's DB-loaded skill list and reconcile its panel shortcuts: matching
/// SKILL slots follow a downgrade or drop with a removed skill (transform skills
/// 3080–3259 are kept, per Java `removeSkill`). Both the skill list and the
/// shortcut edits are persisted; the caller then builds the `Player` from the
/// corrected `chr`.
pub(super) fn filter_skills_on_select(world: &World, chr: &mut data::model::char_data::CharData) {
    use data::model::shortcut::ShortcutType;
    // `onPlayerEnter`'s `if (!isGM() && DecreaseSkillOnDelevel)`.
    if world.data.admin.is_gm(chr.access_level) {
        return;
    }
    let subs: rustc_hash::FxHashMap<i32, i32> = chr
        .skills
        .iter()
        .filter(|&&(_, _, sub)| sub > 0)
        .map(|&(id, _, sub)| (id, sub))
        .collect();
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
    // A downgraded skill loses its enchant (the sub-level belongs to the level
    // it was enchanted at); an untouched one keeps it.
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

/// `Player.restore`: `z = GeoEngine.getHeight(x, y, rset.getInt("z"))`, the
/// stored height put on the geodata before the character is placed.
pub(crate) fn snap_restored_z(world: &World, chr: &mut data::model::char_data::CharData) {
    chr.z = world.geo.get_height(chr.x, chr.y, chr.z);
}
