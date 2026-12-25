//! Lobby / character-management handlers: the AuthLogin → EnterWorld stretch
//! (character list, name check, create/delete/restore/select).

use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_to_client;
use tracing::info;

use crate::db::{self, NewCharacter};
use crate::loginlink::LoginLinkCommand;
use crate::loginlink::SessionKey;
use crate::model::PlayerData;
use crate::model::components::combat::{AttackState, TargetRef};
use crate::model::components::space::ClientPos;
use crate::network::client_packets as cp;
use crate::network::client_packets::session::{AuthLogin, CharacterCreate};
use crate::network::server_packets;
use crate::session::ClientSession;
use crate::world::{WaitingClient, World};

/// `PlayerVariables.INTRO_VIDEO`: set on a new character under
/// `ShowIntroVideo`, consumed by its first `EnterWorld`.
const INTRO_VIDEO_VAR: &str = "INTRO_VIDEO";

/// `ExShowUsm.ERTHEIA_INTRO_FOR_ERTHEIA` / `ERTHEIA_INTRO_FOR_OTHERS`.
const USM_ERTHEIA_INTRO_FOR_ERTHEIA: i32 = 147;
const USM_ERTHEIA_INTRO_FOR_OTHERS: i32 = 148;

/// Port of `RequestCharacterNameCreatable.runImpl`: validate the name, then ask
/// the DB whether it already exists; the reply is `ExIsCharNameCreatable`.
pub(crate) fn handle_request_character_name_creatable(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let Some(name) = cp::session::read_name_creatable(ex_body) else {
        return;
    };
    // INVALID_NAME=4 (Java `isAlphaNumeric` + template) is decided here; the
    // name-exists / length checks need the DB.
    if !is_valid_char_name(world, &name) {
        send_to_client(
            world,
            client_id,
            server_packets::ex_is_char_name_creatable(4),
        );
        return;
    }
    // `FakePlayerData.getProperName(_name) != null` → NAME_ALREADY_EXISTS=2.
    // Java tests it after the DB's name-exists check, which answers the same
    // 2, and before the length check, so it can be decided here.
    if world.data.npc_data.fake_player_proper_name(&name).is_some() {
        send_to_client(
            world,
            client_id,
            server_packets::ex_is_char_name_creatable(2),
        );
        return;
    }
    let _ = world
        .db
        .send(db::DbCommand::CheckNameCreatable { client_id, name });
}

/// Java's `StringUtil.isAlphaNumeric(name) && isValidName(name)`, shared by
/// `CharacterCreate` and `RequestCharacterNameCreatable`: letters and decimal
/// digits only, and the whole name matches `CnameTemplate` (a broken pattern
/// falls back to `.*`, as `ServerConfig` does).
fn is_valid_char_name(world: &World, name: &str) -> bool {
    commons::util::is_alpha_numeric_matching(name, &world.cfg.server.char_name_template)
}

/// Port of `NewCharacter.runImpl`: offer the creatable templates that exist.
pub(crate) fn handle_new_character(world: &mut World, client_id: u32) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let templates: Vec<_> = crate::data::player_template::CREATABLE_CLASSES
        .iter()
        .filter_map(|(class_id, race, _)| {
            world
                .data
                .player_templates
                .get(*class_id)
                .map(|t| (*class_id, *race, t))
        })
        .collect();
    send_to_client(
        world,
        client_id,
        server_packets::new_character_success(&templates),
    );
}

/// Port of `CharacterCreate.runImpl`: cheap validation on the game thread, then
/// hand the insert (name-uniqueness + count) to the DB thread.
pub(crate) fn handle_character_create(world: &mut World, client_id: u32, body: &[u8]) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let Some(pkt) = CharacterCreate::read(body) else {
        return;
    };
    use crate::network::server_packets::char_create_fail as fail;
    // Fail reasons: 16-chars=3, incorrect-name=4, creation-failed=0.
    // Java's `_name.length()` counts UTF-16 units.
    // `ForbiddenNames`: Java rejects a name *containing* any listed substring,
    // case-insensitively — the shipped list is announcement lookalikes, so the
    // rule is about what the name reads as in chat, not what it equals.
    let lowered = pkt.name.to_ascii_lowercase();
    let forbidden = world
        .cfg
        .character
        .forbidden_names
        .iter()
        .any(|bad| lowered.contains(bad.as_str()));
    // `FakePlayerData.getProperName(_name) != null` — a fake player's name,
    // any case, is INCORRECT_NAME. Bites only with `EnableFakePlayers` on.
    let fake = world
        .data
        .npc_data
        .fake_player_proper_name(&pkt.name)
        .is_some();
    let name_ok = !forbidden && !fake && is_valid_char_name(world, &pkt.name);
    let send = |world: &World, body: Vec<u8>| {
        send_to_client(world, client_id, body);
    };
    let utf16_len = pkt.name.encode_utf16().count();
    if !(1..=16).contains(&utf16_len) {
        return send(world, fail(3));
    }
    if !name_ok {
        return send(world, fail(4));
    }
    if !(0..=2).contains(&pkt.face)
        || pkt.hair_style < 0
        || (!pkt.is_female && pkt.hair_style > 4)
        || (pkt.is_female && pkt.hair_style > 6)
        || !(0..=3).contains(&pkt.hair_color)
    {
        return send(world, fail(0));
    }
    let account = match world.clients.get(&client_id) {
        Some(ClientSession::InLobby(s)) => s.account().to_string(),
        _ => return,
    };
    // Every check from here to the template runs, in Java, inside the
    // `CharInfoTable` lock *after* the account count and the name: a refusal
    // goes to the DB thread, which answers TOO_MANY / NAME_EXISTS first and
    // CREATION_FAILED otherwise.
    let refuse = |world: &World, account: String, name: String| {
        let _ = world.db.send(db::DbCommand::RefuseCharacterCreate {
            client_id,
            account,
            name,
        });
    };
    if !(0..=6).contains(&pkt.race) {
        return refuse(world, account, pkt.name);
    }
    // Only base (creatable) classes; template must exist. F253: Java asks for
    // the premium account of `BalthusKnightsEnabled = 1` on the selection
    // screen alone.
    let balthus = world
        .data
        .categories
        .contains("ALLOWED_BALTHUS_CLASSES", pkt.class_id);
    if balthus && !crate::game_loop::admin::premium::may_start_balthus_knight(world, &account) {
        return refuse(world, account, pkt.name);
    }
    let race = if balthus {
        crate::data::player_template::balthus_race(pkt.class_id, pkt.race)
    } else {
        crate::data::player_template::creatable_race(pkt.class_id)
    };
    let Some(race) = race else {
        return refuse(world, account, pkt.name);
    };
    // `Custom/AllowedPlayerRaces.ini` — Java's per-race `switch` in
    // `CharacterCreate`, each arm sending `REASON_CREATION_FAILED`. It
    // switches on the race the client sent, and its Ertheia arm also refuses
    // a male character. Every race is allowed on this dist, so only the
    // Ertheia rule bites unless an operator turns one off.
    if !world.cfg.allowed_races.allows(pkt.race) || (pkt.race == 6 && !pkt.is_female) {
        return refuse(world, account, pkt.name);
    }
    let Some(template) = world.data.player_templates.get(pkt.class_id) else {
        return refuse(world, account, pkt.name);
    };
    // `initNewChar`: with `StartingLocation.ini`'s `CustomStartingLocation`
    // every new character starts at its point; else with
    // `EnableFactionSystem` at `StartingLocation`; otherwise
    // `PlayerTemplate.getCreationPoint`, one of the template's points at
    // random (five per starting class). Both customs are off on the dist.
    let spawn = if world.cfg.custom_misc.custom_starting_location_enabled {
        world.cfg.custom_misc.custom_starting_location
    } else if world.cfg.custom_misc.faction_system_enabled {
        world.cfg.custom_misc.faction_starting_location
    } else {
        template
            .creation_points
            .get(world.roll(template.creation_points.len() as i32) as usize)
            .copied()
            .unwrap_or((0, 0, 0))
    };
    let level = if balthus {
        world.cfg.balthus_knights.level
    } else {
        1
    };
    // Created character starts at full HP/MP (Java: setCurrentHp(getMaxHp())).
    // No equipped gear yet (initial items are added below, then equipped at
    // enter-world where `from_char` recomputes max with the paperdoll).
    let no_mods = crate::model::components::stats::StatModifiers::default();
    let stats = crate::model::components::stats::BaseStats::from_template(template);
    let max_hp =
        crate::model::max_vitals::calc_max_hp(&world.data, template, &stats, level, None, &no_mods)
            as i32;
    let max_mp =
        crate::model::max_vitals::calc_max_mp(&world.data, template, &stats, level, None, &no_mods)
            as i32;
    // Initial skills for the class (Java: getAvailableSkills at its level).
    let skills = world.data.skill_trees.initial_skills(pkt.class_id);
    let items = resolve_initial_items(world, pkt.class_id);
    let (shortcuts, macros) = resolve_initial_shortcuts(world, pkt.class_id, &skills);
    let data = NewCharacter {
        account,
        name: pkt.name,
        race: race.ordinal(),
        class_id: pkt.class_id,
        sex: pkt.is_female as i32,
        face: pkt.face,
        hair_style: pkt.hair_style,
        hair_color: pkt.hair_color,
        x: spawn.0,
        y: spawn.1,
        z: spawn.2,
        level,
        exp: world.data.experience.exp_for_level(level),
        max_hp,
        max_mp,
        skills,
        items,
        shortcuts,
        macros,
        // `CharacterCreate`: only seeded when the system is on, and capped at
        // the pool maximum. 0 on this dist — a fresh character starts drained.
        vitality_points: if world.cfg.character.enable_vitality {
            world
                .cfg
                .character
                .starting_vitality_points
                .min(crate::model::MAX_VITALITY_POINTS)
        } else {
            0
        },
        // The scripts' `ON_PLAYER_CREATE` listeners.
        variables: world
            .script_hooks
            .player_create_listeners
            .iter()
            .flat_map(|listener| listener(race.ordinal()))
            // `initNewChar`: `if (SHOW_INTRO_VIDEO) vars.set(INTRO_VIDEO, true)`.
            .chain(
                world
                    .cfg
                    .character
                    .show_intro_video
                    .then(|| (INTRO_VIDEO_VAR.to_string(), "true".to_string())),
            )
            .collect(),
    };
    let _ = world
        .db
        .send(db::DbCommand::CreateCharacter { client_id, data });
}

/// Port of `CharacterCreate.initNewChar`'s equipment loop: replay
/// `initialEquipment.xml` for `class_id` through a scratch `Inventory` (adding
/// starting adena too), so slot-conflict resolution matches
/// `Inventory::equip_item` by construction, then read the final state back out
/// as DB-ready rows.
pub(crate) fn resolve_initial_items(world: &World, class_id: i32) -> Vec<db::NewItem> {
    use crate::data::item_data;
    use crate::model::inventory::Inventory;

    let catalog = &world.data.item_data;
    let mut inv = Inventory::new();
    let mut next_temp_id = -1;
    let mut alloc = || {
        let id = next_temp_id;
        next_temp_id -= 1;
        id
    };

    for entry in world.data.initial_equipment.get(class_id) {
        let object_id = inv.add_item(catalog, alloc(), entry.item_id, entry.count);
        if entry.equipped {
            inv.equip_item(
                catalog,
                object_id,
                crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
            );
        }
    }
    if world.starting_adena > 0 {
        inv.add_item(catalog, alloc(), item_data::ADENA_ID, world.starting_adena);
    }

    inv.items()
        .iter()
        .map(|item| db::NewItem {
            item_id: item.item_id,
            count: item.count,
            paperdoll_index: inv.paperdoll_slot_of(item.object_id),
        })
        .collect()
}

/// Port of `InitialShortcutData.registerAllShortcuts`' filtering half —
/// global + class `initialShortcuts.xml` entries, minus SKILL slots the new
/// character won't know and MACRO slots without an (enabled) preset; the
/// referenced presets ride along for `character_macroses`. ITEM entries keep
/// their item id — the DB thread resolves the created item's object id (and
/// drops entries whose item the class didn't receive), see
/// `db::create_character`.
pub(crate) fn resolve_initial_shortcuts(
    world: &World,
    class_id: i32,
    initial_skills: &[(i32, i32)],
) -> (Vec<db::NewShortcut>, Vec<crate::model::shortcut::Macro>) {
    use crate::model::shortcut::ShortcutType;
    let data = &world.data.initial_shortcuts;
    let mut shortcuts = Vec::new();
    let mut macros: Vec<crate::model::shortcut::Macro> = Vec::new();
    for sc in data.global().iter().chain(data.for_class(class_id)) {
        match sc.kind {
            ShortcutType::Skill if !initial_skills.iter().any(|&(id, _)| id == sc.id) => continue,
            ShortcutType::Macro => match data.macro_preset(sc.id) {
                Some(preset) => {
                    if !macros.iter().any(|m| m.id == preset.id) {
                        macros.push(preset.clone());
                    }
                }
                None => continue,
            },
            _ => {}
        }
        shortcuts.push(db::NewShortcut {
            slot: sc.slot,
            page: sc.page,
            kind: sc.kind,
            id: sc.id,
            level: sc.level,
        });
    }
    (shortcuts, macros)
}

/// `CharacterDeleteFailType` ordinals, as `CharDeleteFail` writes them.
const DELETE_FAIL_PLEDGE_MEMBER: i32 = 2;
const DELETE_FAIL_PLEDGE_MASTER: i32 = 3;
const DELETE_FAIL_COMMISSION: i32 = 5;
const DELETE_FAIL_MENTOR: i32 = 6;
const DELETE_FAIL_MENTEE: i32 = 7;
const DELETE_FAIL_MAIL: i32 = 8;

/// `MailManager.getMailsInProgress`: regular mail with attachments, still
/// held by either side and not returned.
fn mails_in_progress(world: &World, char_id: i32) -> usize {
    world
        .mail
        .messages
        .values()
        .filter(|m| m.mail_type == crate::model::mail::MailType::Regular)
        .filter(|m| m.has_attachments && !m.returned)
        .filter(|m| {
            (m.receiver_id == char_id && !m.deleted_by_receiver)
                || (m.sender_id == char_id && !m.deleted_by_sender)
        })
        .count()
}

/// `GameClient.markToDeleteChar`'s refusals, in Java's order. Java's
/// commission check compares an item's object id with the character's, so it
/// never refuses; the port asks whether the character has anything listed
/// (F115). Java looks the clan up by the character's *class* id, so its two
/// clan refusals never fire either; the clan id is used here (F110).
fn delete_refusal(world: &World, char_id: i32, clan_id: i32) -> Option<i32> {
    if crate::game_loop::social::mentoring::is_mentor(world, char_id) {
        return Some(DELETE_FAIL_MENTOR);
    }
    if crate::game_loop::social::mentoring::is_mentee(world, char_id) {
        return Some(DELETE_FAIL_MENTEE);
    }
    if crate::game_loop::commerce::commission::has_listings(world, char_id) {
        return Some(DELETE_FAIL_COMMISSION);
    }
    if mails_in_progress(world, char_id) > 0 {
        return Some(DELETE_FAIL_MAIL);
    }
    let clan = world.clans.get(&clan_id).filter(|_| clan_id > 0)?;
    Some(if clan.leader_id == char_id {
        DELETE_FAIL_PLEDGE_MASTER
    } else {
        DELETE_FAIL_PLEDGE_MEMBER
    })
}

/// Port of `CharacterDelete.runImpl`: mark the slot's character for deletion.
/// Whatever the outcome, Java ends with `new CharSelectionInfo(account,
/// playOkID1, 0)`: the list again, with the first slot highlighted. No flood
/// protector: Java's is commented out on this packet.
pub(crate) fn handle_character_delete(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = cp::session::read_char_slot(body) else {
        return;
    };
    let ClientSession::InLobby(s) = (match world.clients.get(&client_id) {
        Some(cs) => cs,
        None => return,
    }) else {
        return;
    };
    let account = s.account().to_string();
    let Some(chr) = s.char_at(slot) else {
        s.send(server_packets::char_delete_fail(1)); // UNKNOWN
        reload_list_first_active(world, client_id, account);
        return;
    };
    let (char_id, char_name) = (chr.object_id, chr.name.clone());
    if let Some(reason) = delete_refusal(world, char_id, chr.clan_id) {
        s.send(server_packets::char_delete_fail(reason));
        reload_list_first_active(world, client_id, account);
        return;
    }
    s.send(server_packets::char_delete_success());
    // `LOGGER_ACCOUNTING.info("Delete, " + objectId + ", " + this)`.
    crate::game_loop::net::record_accounting(world, client_id, "char_delete", Some(&char_name));
    crate::game_loop::mail::on_character_deleted(world, &char_name);
    if world.delete_days == 0 {
        let _ = world.db.send(db::DbCommand::DeleteCharacter { char_id });
        reload_list_first_active(world, client_id, account);
    } else {
        set_list_first_active(world, client_id);
        let delete_time = commons::util::now_millis() + world.delete_days as i64 * 86_400_000;
        let _ = world.db.send(db::DbCommand::MarkDelete {
            client_id,
            account,
            char_id,
            delete_time,
        });
    }
}

/// `CharSelectionInfo(account, playOkID1, 0)`: the next list this lobby
/// receives highlights slot 0 rather than the most recently played character.
fn set_list_first_active(world: &mut World, client_id: u32) {
    if let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id) {
        s.state.next_active_id = 0;
    }
}

/// Reload the account's list and send it with slot 0 highlighted.
fn reload_list_first_active(world: &mut World, client_id: u32, account: String) {
    set_list_first_active(world, client_id);
    let _ = world
        .db
        .send(db::DbCommand::LoadCharacters { client_id, account });
}

/// Port of `CharacterRestore.runImpl`: clear the deletion timer, then send
/// the list with slot 0 highlighted, as Java does even for an empty slot.
pub(crate) fn handle_character_restore(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = cp::session::read_char_slot(body) else {
        return;
    };
    let ClientSession::InLobby(s) = (match world.clients.get(&client_id) {
        Some(cs) => cs,
        None => return,
    }) else {
        return;
    };
    let account = s.account().to_string();
    let Some(chr) = s.char_at(slot) else {
        reload_list_first_active(world, client_id, account);
        return;
    };
    let char_id = chr.object_id;
    // `LOGGER_ACCOUNTING.info("Restore, " + objectId + ", " + this)`.
    crate::game_loop::net::record_accounting(world, client_id, "char_restore", Some(&chr.name));
    set_list_first_active(world, client_id);
    let _ = world.db.send(db::DbCommand::RestoreCharacter {
        client_id,
        account,
        char_id,
    });
}

/// Port of `CharacterSelect.runImpl`: build the chosen character's `Player`,
/// move to the entering state, and send `CharSelected` (starts the loading
/// screen; the client then sends `EnterWorld`).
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
    if super::secondary_auth::gate_character_select(world, client_id) {
        return;
    }
    let ClientSession::InLobby(s) = (match world.clients.get(&client_id) {
        Some(cs) => cs,
        None => return,
    }) else {
        return;
    };
    let Some(mut chr) = s.char_at(slot).cloned() else {
        return;
    };
    let account = s.account().to_string();
    let ip = s.addr.ip().to_string();
    // "Disconnect offline trader": the character is still in the world — an
    // offline shop, or a disconnect still waiting out its combat time. Java
    // stores and removes it, then loads the character from the database. The
    // lobby's copy predates that store, so the list is reloaded first and
    // the select resumes from `on_characters_loaded`.
    if world
        .objects
        .get_component::<crate::model::Player>(&chr.object_id)
        .is_some()
    {
        if crate::game_loop::commerce::offline_trade::is_offline_trader(world, chr.object_id) {
            crate::game_loop::commerce::offline_trade::remove_trader(world, chr.object_id);
        } else {
            crate::game_loop::events::tvt::on_player_logout(world, chr.object_id);
            crate::game_loop::net::store_and_remove_player(world, chr.object_id);
        }
        if let Some(ClientSession::InLobby(s)) = world.clients.get_mut(&client_id) {
            s.state.pending_select = Some(slot);
        }
        let _ = world
            .db
            .send(db::DbCommand::LoadCharacters { client_id, account });
        return;
    }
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
        if in_game as i32 >= limit {
            // No recipient: this fires at character select, before the
            // player is in the world — Java's `getHtm(null, path)` case, so
            // no `GMDebugHtmlPaths` line either way.
            let html = crate::data::htm_cache::read_htm(format!(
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
        let html = crate::data::htm_cache::read_htm(format!(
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
    let mut bundle = crate::model::Player::from_char(&world.data, &chr);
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
        crate::model::game_time::game_time_minutes(),
    );

    // Transition InLobby → Entering, holding the built Player bundle.
    if let Some(ClientSession::InLobby(s)) = world.clients.remove(&client_id) {
        let s = s.into_entering(bundle);
        // `cha.setOnlineStatus(true, true)`.
        let _ = world.db.send(crate::db::DbCommand::UpdateOnlineStatus {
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
    bundle: &mut crate::model::PlayerData,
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
        let _ = world.db.send(crate::db::DbCommand::DeleteQuestRows {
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
fn filter_skills_on_select(world: &World, chr: &mut crate::model::char_data::CharData) {
    use crate::model::shortcut::ShortcutType;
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

/// Port of `EnterWorld.runImpl` (minimal): register the player in the world and
/// send `UserInfo` so the character appears with correct stats. The long tail of
/// enter-world packets (inventory, skills, shortcuts, quests, …) is deferred.
pub(crate) fn handle_enter_world(world: &mut World, client_id: u32) {
    let Some(ClientSession::Entering(s)) = world.clients.remove(&client_id) else {
        // Not in the entering state; ignore (Java gates by ENTERING).
        if let Some(cs) = world.clients.remove(&client_id) {
            world.clients.insert(client_id, cs);
        }
        return;
    };
    let (session, mut bundle) = s.into_ingame();
    // Clan-leader flag comes from the live clan table (Java reads it off
    // the restored `Clan` object) — fix it before the first UserInfo.
    if let Some(clan) = world.clans.get(&bundle.player.clan_id) {
        bundle.player.clan_leader = clan.leader_id == bundle.player.object_id;
        bundle.player.pledge_class = crate::model::clan::pledge_class_floor(
            clan.pledge_class_of(bundle.player.object_id),
            bundle.player.is_noble,
            bundle.player.is_hero,
        );
    } else {
        // Java `Player.restore`: a clanless noble holds pledge class 5, a
        // clanless hero 8.
        bundle.player.clan_leader = false;
        bundle.player.pledge_class = crate::model::clan::pledge_class_floor(
            0,
            bundle.player.is_noble,
            bundle.player.is_hero,
        );
    }

    // `Player.rewardSkills` on char-load: grant any reachable skills the book
    // is missing (autoGet always; with `AutoLearnSkills`, every reachable class
    // skill). Runs before the skill/shortcut burst below so both reflect the
    // grants. The player isn't in `world.objects` yet, so we apply to `bundle`.
    let learned = {
        let (granted, removed) = crate::game_loop::death::reward_skill_grants(
            &world.data,
            &world.cfg.character,
            bundle.player.class_id,
            bundle.player.race,
            bundle.player.level,
            &bundle.skills.0,
            bundle.player.is_gm(&world.data),
            bundle.player.is_dual_class_active(),
            &|_| false,
        );
        // `getAllAvailableSkills`' `player.removeSkill(skill)` (auto-learn
        // only): the known skill and its shortcuts go, 3080-3259 excepted.
        for id in removed {
            bundle.skills.0.remove(&id);
            if !(3080..=3259).contains(&id) {
                bundle.shortcuts.0.retain(|_, sc| {
                    !(sc.kind == crate::model::shortcut::ShortcutType::Skill && sc.id == id)
                });
            }
        }
        // `rewardSkills`' race-tree loop: outside the count below.
        let race_skills = crate::game_loop::death::race_skill_grants(
            &world.data,
            bundle.player.race,
            bundle.player.level,
            &bundle.skills.0,
        );
        // `skillCounter`: the skills not known before, upgrades left out.
        let learned = crate::game_loop::death::new_skill_count(&granted, &bundle.skills.0);
        bundle.skills.0.extend(race_skills);
        for &(id, lvl) in &granted {
            bundle.skills.0.insert(id, lvl);
            // Memory-first: the grant and any matching shortcut level-bump land
            // in the in-memory bundle only; they persist on the next flush.
            for sc in bundle.shortcuts.0.values_mut() {
                if sc.kind == crate::model::shortcut::ShortcutType::Skill && sc.id == id {
                    sc.level = lvl;
                }
            }
        }
        learned
    };

    // `Player.restore` ends with `refreshOverloaded(false)` and
    // `refreshExpertisePenalty()`, before the player has a client: nothing is
    // sent, and the burst below carries the penalties.
    crate::game_loop::stats::weight::apply_at_load(world, &mut bundle);
    crate::game_loop::skills::expertise::apply_at_load(world, &mut bundle);

    // Delevel skill corrections already ran at character select
    // (`filter_skills_on_select`), so `bundle` carries the filtered skills and
    // already-correct passive stats — nothing to redo here.

    // `EnterWorld`'s faction block (off on the dist): a player of a side
    // wears its colours. Java sets them before `spawnMe`; here they go on
    // ahead of the first `UserInfo`, so the burst carries them too.
    crate::game_loop::character::good_evil::enter_world_colors(world, &mut bundle.player);
    let faction_greeting =
        crate::game_loop::character::good_evil::enter_world_greeting(world, &bundle.player);

    // `vars.remove(INTRO_VIDEO)`: the flag goes with the first login.
    let intro_video = world.cfg.character.show_intro_video
        && bundle.variables.0.remove(INTRO_VIDEO_VAR).is_some();
    let name = bundle.player.name.clone();
    let object_id = bundle.player.object_id;
    let class_id_for_log = bundle.player.class_id;
    // Take the persisted buffs off the bundle before it's consumed; they're
    // re-applied below, once the entity exists.
    let pending_buffs = std::mem::take(&mut bundle.pending_buffs);
    let illegal_skills = std::mem::take(&mut bundle.illegal_skills);
    // The player enters the store ahead of the burst, but its session joins
    // `world.clients` only after it: like Java's `Player` before
    // `setClient`, whatever the restore below sends goes nowhere.
    spawn_into(bundle, world);
    restore_char_data(world, object_id);

    let Some(view) = crate::model::PlayerView::of(&world.objects, object_id) else {
        world
            .clients
            .insert(client_id, ClientSession::InGame(session));
        return;
    };
    let mut view = view;
    view.clan_crest_large_id =
        crate::game_loop::character::player_info::clan_crest_large_id(world, view.p.clan_id);
    let player = view.p;
    let objects = &world.objects;
    let variables =
        objects.get_component::<crate::model::components::player::PlayerVariables>(&object_id);
    let empty_variables = crate::model::components::player::PlayerVariables::default();
    let variables = variables.unwrap_or(&empty_variables);
    let data = &world.data;
    use crate::game_loop::combat::pvp;
    use crate::game_loop::items::{enchant, item_mana};
    use crate::network::enter_world as ew;
    use crate::network::user_info::user_info;

    // The enter-world packet burst (EnterWorld.runImpl). Inventory real as
    // of G5, skills G6, shortcuts/macros G9.6, friends G10, quest lists
    // G11, henna G16, mail G30 — the henna block goes out below and the
    // unread-mail notice rides `mail::on_enter_world` at the end of the burst.
    session.send(user_info(
        &view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    // `EnterWorld`: the vitality block only goes out when the system is on.
    if world.cfg.character.enable_vitality {
        let bonus = if player.vitality_points > 0 {
            world.cfg.rates.rate_vitality_exp_multiplier
        } else {
            1.0
        };
        let items_used =
            variables.get_int(crate::model::components::player::VITALITY_ITEMS_USED, 0);
        session.send(ew::ex_vitality_effect_info(
            player,
            bonus,
            items_used,
            world.cfg.rates.vitality_max_items_allowed,
        ));
    }
    // `MacroList.sendAllMacros` — one packet per stored macro (or one empty
    // LIST packet), in Java's position before the bookmark/item lists.
    if let Some(macros) =
        objects.get_component::<crate::model::components::player::Macros>(&object_id)
    {
        for pkt in server_packets::send_all_macros(macros) {
            session.send(pkt);
        }
    }
    session.send(ew::ex_get_bookmark_info(player));
    // Every row available here: the conditions need the player in the world
    // store, so `conditions::on_enter_world` re-sends the red (and race-hidden
    // look) ones after spawn.
    for pkt in ew::item_lists(view.inventory, data, &ew::OwnerRows::default()) {
        session.send(pkt);
    }
    if let Some(shortcuts) =
        objects.get_component::<crate::model::components::player::Shortcuts>(&object_id)
    {
        session.send(server_packets::shortcut_init(
            shortcuts,
            crate::game_loop::items::appearance::shortcut_item_tail(
                Some(view.inventory),
                data,
                player.race,
            ),
        ));
    }
    session.send(ew::ex_basic_action_list(data));
    // Java `EnterWorld` sends `HennaInfo` here, inside the burst and ahead of
    // the welcome message — with the player's real worn dyes (their stat bonus
    // is already folded into the UserInfo above).
    let empty_henna = crate::model::components::skills::HennaSlots::default();
    session.send(crate::game_loop::character::henna::henna_info_packet(
        world,
        player.class_id,
        objects
            .get_component::<crate::model::components::skills::HennaSlots>(&object_id)
            .unwrap_or(&empty_henna),
        variables,
    ));
    // `sendSkillList()`: the book, the item, option and agathion grants of
    // the restore, and the penalty skills set at load. Clan skills aren't
    // applied yet (the clan login hook runs after the player is registered
    // and re-sends the merged list).
    if let Some(pkt) = crate::game_loop::helpers::skill_list_packet(world, object_id) {
        session.send(pkt);
    }
    session.send(ew::acquire_skill_list(
        player,
        view.skills,
        objects.get_component::<crate::model::components::skills::ReplacedSkills>(&object_id),
        data,
        world.cfg.character.maximum_player_level,
    ));
    // Initial burst carries 0 charges/souls; a fresh login never has Force or
    // souls built up. The weight and grade penalties are the ones set at load.
    let expertise_penalty = objects
        .get_component::<crate::model::components::stats::ExpertisePenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    session.send(ew::etc_status_update(
        0,
        0,
        objects
            .get_component::<crate::model::components::stats::WeightPenalty>(&object_id)
            .map_or(0, |w| w.level),
        expertise_penalty.weapon,
        expertise_penalty.armor,
        0,
    ));
    // A clan member gets the clan packets from `clans::on_enter_world`; the
    // clanless get the recruitment-board alarm instead.
    if player.clan_id == 0 {
        session.send(server_packets::ex_pledge_waiting_list_alarm());
    }
    session.send(ew::ex_subjob_info(player, ew::SUBJOB_NO_CHANGES));
    session.send(ew::ex_user_info_inven_weight(
        object_id,
        view.inventory,
        data,
        crate::game_loop::stats::weight::max_load(world, object_id),
    ));
    session.send(ew::ex_adena_inven_count(view.inventory));
    session.send(ew::ex_storage_max_count(
        player.race,
        player.is_gm(&world.data),
        &world.cfg.character,
        view.mods,
    ));
    session.send(ew::ex_user_info_equip_slot(
        object_id,
        view.inventory,
        &world.data.appearance,
        player.race,
        None,
    ));
    // The faction welcome, where Java says it: after the mail count, before
    // `Quest.playerEnter` and the quest list.
    if let Some(text) = &faction_greeting {
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(text.clone())],
        ));
        session.send(server_packets::ex_show_screen_message(text, 2, 10000));
    }
    if let Some(quests) =
        objects.get_component::<crate::model::components::social::Quests>(&object_id)
    {
        session.send(ew::quest_list(quests, |name| world.quests.quest_id(name)));
    }
    session.send(ew::ex_rotation(object_id, view.pos.heading));
    // `L2FriendList` — the real roster (Java sends it at this spot).
    if let Some(friends) =
        objects.get_component::<crate::model::components::social::Friends>(&object_id)
    {
        session.send(crate::game_loop::social::friends::l2_friend_list_packet(
            world, friends,
        ));
    }
    // `EnterWorld`'s intro video: a new character's first entry plays it,
    // Balthus Knights excepted.
    if intro_video
        && !world
            .data
            .categories
            .contains("ALLOWED_BALTHUS_CLASSES", player.class_id)
    {
        session.send(server_packets::ex_show_usm(
            if player.race == crate::enums::Race::Ertheia.ordinal() {
                USM_ERTHEIA_INTRO_FOR_ERTHEIA
            } else {
                USM_ERTHEIA_INTRO_FOR_OTHERS
            },
        ));
    }
    if let Some(reuses) =
        objects.get_component::<crate::model::components::skills::Reuses>(&object_id)
    {
        session.send(server_packets::skill_cool_time(
            reuses,
            world.tick,
            &world.data.skill_data,
        ));
    }
    // `EnterWorld`: the recommendation panel state.
    session.send(server_packets::ex_vote_system_info(
        player.rec_left,
        player.rec_have,
    ));

    // Register the player in the world and re-send UserInfo (Java does both).
    session.send(user_info(
        &view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    // No ExSetCompassZoneCode here: Java's EnterWorld never sends one — the
    // first revalidateZone below pushes the real code (0x08–0x0F). Sending an
    // out-of-range code (e.g. 0) leaves the client in an unknown zone state
    // where it refuses to open the world map.
    session.send(ew::move_to_location(object_id, view.pos));
    for kind in 0..4 {
        session.send(ew::ex_auto_soul_shot(0, true, kind));
    }
    session.send(ew::abnormal_status_update(
        &crate::model::components::skills::Buffs::default(),
        world.tick,
    ));
    session.send(ew::system_message(ew::SM_WELCOME));
    // `giveAvailableSkills` notice (only the `AutoLearnSkills` path shows it).
    if world.cfg.character.auto_learn_skills && learned > 0 {
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_2,
            &[server_packets::SmParam::Text(format!(
                "You have learned {learned} new skills."
            ))],
        ));
    }

    info!(
        "GameLoop: '{name}' entered the world ({} online).",
        world.objects.count::<crate::model::Player>()
    );
    world
        .clients
        .insert(client_id, ClientSession::InGame(session));
    // Java `restoreSkills`' skill check reports through
    // `Util.handleIllegalPlayerAction(..., BROADCAST)`. The *finding* is made
    // in `from_char`, which runs at character select against `&GameData` and
    // has no world; reporting has to wait until there is an entity to name, so
    // it happens here, one line into enter-world.
    //
    // `BROADCAST` is passed explicitly rather than through
    // `DefaultPunish` — Java hard-codes it at this call site, and it is the
    // right level: an illegal row is very often a bug or an old build's
    // leftovers rather than a player cheating, so it tells the GMs and stops.
    for (skill_id, level) in &illegal_skills {
        let skill_name = world
            .data
            .skill_data
            .get(*skill_id, *level)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        crate::game_loop::moderation::punishment::handle_illegal_player_action(
            world,
            object_id,
            &format!(
                "Player {name} has invalid skill {skill_name} ({skill_id}/{level}), \
                 class:{class_id_for_log}"
            ),
            crate::model::punishment::IllegalActionPunishment::Broadcast,
        );
    }

    // `EnterWorld`'s instance restore (`RestorePlayerInstance`): put the player
    // back into the instance they logged out of, if it is still running.
    crate::game_loop::space::instances::restore_on_login(world, object_id);
    // `EnterWorld`: the month's Ruler of the Ceremony of Chaos.
    crate::game_loop::events::ceremony_of_chaos::on_login(world, object_id);
    // `EnterWorld`'s over-enchant sweep, before the protection window so a
    // punished login is still punished.
    enchant::over_enchant_sweep(world, object_id);
    // `EnterWorld`: `if (PLAYER_SPAWN_PROTECTION > 0) setSpawnProtection(true)`
    // — the grace period against aggressive monsters, ended by the first
    // deliberate action (`game_loop::spawn_protection`).
    crate::game_loop::combat::spawn_protection::arm(world, object_id);
    // Trandon's `onLogin`: the certification skills, never stored. A login
    // listener, so after the burst's skill list: it goes again when they
    // added anything.
    if crate::game_loop::character::certification::restore(world, object_id) {
        crate::game_loop::admin::refresh_skill_list(world, object_id);
    }
    // Java `EnterWorld`'s clan-notice popup: an enabled notice greets every
    // member at login (`data/html/clanNotice.htm`).
    show_clan_notice_at_login(world, client_id, object_id);
    // Java `restoreCharData`/`addSkill` also pumps armor-conditioned passives
    // (Spellcraft/Magician's Movement) at enter-world: a robe-wearing mystic
    // logs in with the casting/attack-speed bonus already folded in. The
    // restore ran it once; this covers the certification passives.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // Java `EnterWorld` → `restoreEffects` (buff half): the buffs the character
    // logged out with come back, each resuming the remaining time it had at
    // logout — offline time doesn't burn buff duration. Runs after the passive
    // pumps so the buff modifiers stack on top of the same base the cast-time
    // path would have seen, and before the spawn broadcast so nearby players
    // get a `CharInfo` that already carries the buffed speed and visuals.
    crate::game_loop::skills::effects::restore_persisted_buffs(world, object_id, &pending_buffs);
    crate::game_loop::items::item_reuse::send_restored_groups(world, client_id, object_id);
    // `EnterWorld`: `ExBeautyItemList` when the race and sex have a list.
    crate::game_loop::character::beauty_shop::send_item_list(world, object_id);
    // Java `EnterWorld.runImpl`'s GM branch: apply the configured default GM
    // state (builder-hide / invul / invis / silence / diet) before the spawn
    // broadcast, so an invisible GM is never described to nearby players.
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data))
    {
        crate::game_loop::admin::apply_gm_startup(world, client_id, object_id);
    }
    // Java `spawnMe` → `World.addVisibleObject`: mutual CharInfo with every
    // player visible from the spawn region.
    crate::game_loop::space::visibility::on_enter_world(world, client_id, object_id);
    // The summons that were out at logout come back with the first action
    // (`spawn_protection::on_action_request`), not here.
    // Java `EnterWorld`, immediately after `spawnMe`: a character who logged
    // out wielding a cursed weapon comes back cursed — transform, skill and the
    // `isCursedWeaponEquipped()` flag every gate reads. Also sweeps a leftover
    // Zariche/Akamanah out of the bag of someone no longer cursed.
    crate::game_loop::items::cursed_weapon::on_enter_world(world, client_id, object_id);
    // Schedule the first periodic autosave (Java `PlayerAutoSaveTaskManager.add`)
    // one interval out; `game_loop::autosave_tick` flushes and reschedules it.
    let due = world.tick + world.cfg.character.character_data_store_interval_ticks;
    world.player_autosave_due.insert(object_id, due);
    // Java `restore` → `startRecoGiveTask`: the per-player fixed-rate task that
    // hands out recommendations-to-give (10 after 2 h, then 1 hourly).
    crate::game_loop::character::reco::start_reco_give_task(world, object_id);
    crate::game_loop::siege::set_side_on_login(world, object_id);
    // Java `EnterWorld` → `player.revalidateZone(true)` — initial zone set +
    // compass code at the spawn point.
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    // Pledge window to the member + online ping to the rest of the clan.
    crate::game_loop::clans::on_enter_world(world, client_id, object_id);
    // `EnterWorld.notifySponsorOrApprentice` — tell the other half of an
    // academy mentorship that their partner is on.
    crate::game_loop::clans::academy::notify_partner_on_login(world, object_id);
    // "Your friend just logged in" to online friends — after the clan and
    // sponsor notices, as in Java; `FriendStatus(ONLINE)` follows in the
    // `onPlayerEnter` block below.
    crate::game_loop::social::friends::on_enter_world(world, object_id);
    // Re-apply Olympiad hero status to a crowned character.
    crate::game_loop::olympiad::on_enter_world(world, object_id);
    // `EnterWorld`: `player.updatePvpTitleAndColor(false)` — a returning player
    // wears the rung their PvP count already earned, without a broadcast (the
    // enter-world burst carries it).
    pvp::update_pvp_title_and_color(world, object_id, false);
    // Re-apply / lift jail (Java `JailHandler.onPlayerLogin`, G31).
    crate::game_loop::moderation::punishment::on_enter_world(world, client_id, object_id);
    // Unread-mail badge + the "you have mail" notice (G30).
    crate::game_loop::mail::on_enter_world(world, object_id);
    // `Player.onPlayerEnter` → `startWarnUserTakeBreak`.
    crate::game_loop::character::take_break::start(world, object_id);
    // `onPlayerEnter` → `notifyFriends(FriendStatus.MODE_ONLINE)`.
    crate::game_loop::social::friends::notify_online(world, object_id);
    // `Player.onPlayerEnter`: the zones' `onPlayerLoginInside` (a long absence
    // from a boss lair ends in town), then the `ON_PLAYER_LOGIN` listeners —
    // the tutorial window's entry point (it queues its own 26 s timer).
    let last_access = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map_or(0, |p| p.last_access);
    crate::game_loop::space::zones::on_player_login_inside(world, object_id, last_access);
    crate::game_loop::quests::notify_login(world, client_id, object_id);
    // …and `PremiumManager`'s: the premium flag (`ExBrPremiumState`).
    crate::game_loop::admin::premium::on_enter_world(world, object_id);
    crate::game_loop::upkeep::announcements::show(world, client_id, object_id);
    crate::game_loop::upkeep::restart::send_login_notice(world, client_id);
    // `EnterWorld`'s `.expoff` notice.
    if crate::game_loop::helpers::player_var(world, object_id, "EXPOFF") == Some("true") {
        crate::game_loop::helpers::send_message(world, client_id, "Experience gain is disabled.");
    }
    // SkillTransfer's login listener (with `SkillCheckEnable`).
    crate::game_loop::character::skill_transfer::on_enter_world(world, object_id);
    // The `loginmonth` and `loginweekend` daily missions, on the same event.
    crate::game_loop::clans::mission::on_login(world, object_id);
    // `AutoPlay`'s `ON_PLAYER_LOGIN`: the saved panel, and `ResumeAutoPlay`.
    crate::game_loop::automation::play::on_login(world, client_id, object_id);
    // `OnPlayerMenteeStatus` / `OnPlayerMentorStatus`, right after the login
    // event.
    crate::game_loop::social::mentoring::on_enter_world(world, object_id);
    // `EnterWorld`: Dimensional Merchant items waiting → `ExNotifyPremiumItem`.
    crate::game_loop::items::premium_items::on_enter_world(world, client_id, object_id);
    // Java `EnterWorld`'s `onTransaction(player, true, false)`: this character
    // is back for real, so whatever offline-shop rows it left behind go away.
    crate::game_loop::commerce::offline_trade::on_enter_world(world, object_id);
    // `PcCafePointsManager.run(player)` — arm the retail-like PA-point timer.
    crate::game_loop::character::pc_cafe::on_enter_world(world, object_id);
    // Java `EnterWorld`'s inventory sweep: every *worn* shadow item spends a
    // point of mana on login and re-arms its 60 s beat, so a shadow weapon
    // can't be parked at the character screen to make it last forever.
    item_mana::on_enter_world(world, object_id);
    // …and its `isTimeLimitedItem` half: what expired while away goes now.
    crate::game_loop::items::life_time::on_enter_world(world, object_id);
    // The item rows `Item.isAvailable()` draws red, now the player is spawned.
    crate::game_loop::items::conditions::on_enter_world(world, object_id);
    // `PetitionManager.checkPetitionMessages`: a pending consultation replays.
    crate::game_loop::moderation::petition::on_enter_world(world, object_id);
    // `PlayerStat.setStartingExp` — the bot report's "no XP since connecting".
    crate::game_loop::moderation::bot_report::on_enter_world(world, object_id);
    // `if (getClanJoinExpiryTime() > currentTimeMillis())`: still under the
    // penalty of a recent dismissal.
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.clan_join_expiry_time > world.now_millis())
    {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN_YOU_ARE_NOT_ALLOWED_TO_JOIN_ANOTHER_CLAN_FOR_24_HR,
        );
    }
    // `checkBirthDay`: the day's greeting, or the countdown to it.
    crate::game_loop::upkeep::birthday::on_enter_world(world, object_id);
    // `ExAcquireAPSkillList` and, with world chat on, `ExWorldChatCnt`.
    crate::game_loop::skills::ability::send_ap_skill_list(world, object_id);
    if world.cfg.general.world_chat_enabled {
        let left = crate::game_loop::social::chat::world_chat_points_left(world, object_id);
        send_to_client(world, client_id, server_packets::ex_world_chat_cnt(left));
    }

    // Java `EnterWorld`: a character that logged out dead comes back dead —
    // re-open the death dialog.
    if is_dead(world, object_id) {
        // Java re-sends the same `Die` the death itself built, so a character
        // who logged out dead comes back to the *same* restart buttons.
        let opts = crate::game_loop::death::die_options(world, object_id);
        send_to_client(world, client_id, server_packets::die(object_id, opts));
    }

    crate::game_loop::siege::leave_battlefield_on_login(world, object_id);

    // "EnterWorld has finished."
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
    {
        p.entered_world = true;
    }
}

/// The half of Java's `Player.restore` that needs the live player, run before
/// its session is registered, so it sends nothing (Java's `Player.sendPacket`
/// does nothing while `_client` is null): `Inventory.restore`'s equip
/// listeners (`applyItemSkills`: item skills, enchant options, soul
/// crystals, agathion charms, runes) and the augment bonuses, then
/// `restoreCharData`'s dye skills, dual-class skills and ability check, then
/// `recalculateStats(false)`, `refreshOverloaded(false)` and
/// `refreshExpertisePenalty()`. The EnterWorld burst that follows reads it
/// all off the live player.
///
/// The penalties were already set on the bundle at load
/// (`expertise::apply_at_load`, `weight::apply_at_load`); the refreshes
/// here move them only when a grant above did (an Expertise rune's
/// `CrystalGradeModify`, a weight-limit item).
pub(crate) fn restore_char_data(world: &mut World, object_id: i32) {
    crate::game_loop::stats::options::apply_equipped_item_options(world, object_id);
    crate::game_loop::items::enchant_options::apply_equipped(world, object_id);
    crate::game_loop::items::ensoul::apply_equipped(world, object_id);
    crate::game_loop::items::agathion::apply_equipped(world, object_id);
    crate::game_loop::items::item_skills::apply_at_enter_world(world, object_id);
    crate::game_loop::character::henna::grant_worn_skills(world, object_id);
    crate::game_loop::character::henna::schedule_worn_expiries(
        world,
        object_id,
        commons::util::now_millis(),
    );
    crate::game_loop::character::subclass::restore_dual_skills(world, object_id);
    crate::game_loop::skills::ability::check_ability_skill_count(world, object_id);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, object_id);
}

/// Port of `clientpackets/AuthLogin.runImpl`: register the account on this game
/// server and ask the login server to validate the session key.
pub(crate) fn handle_auth_login(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = AuthLogin::read(body) else {
        return;
    };
    if pkt.login_name.is_empty() {
        world.clients.remove(&client_id); // closeNow
        return;
    }
    // Only valid once, from a still-connecting client (Java: accountName == null).
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::Connecting(_))
    ) {
        return;
    }
    let account = pkt.login_name;
    // addGameServerLogin: reject a duplicate login for the account.
    if world.login.accounts_in_gameserver.contains_key(&account) {
        world.clients.remove(&client_id); // close(null)
        return;
    }
    world
        .login
        .accounts_in_gameserver
        .insert(account.clone(), client_id);
    let key = SessionKey::new(pkt.login_key1, pkt.login_key2, pkt.play_key1, pkt.play_key2);
    world.login.waiting.insert(
        account.clone(),
        WaitingClient {
            client_id,
            session_key: key,
        },
    );
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::PlayerAuthRequest { account, key });
}

/// Java `EnterWorld`'s `showClanNotice` block: a clan member whose clan has
/// its notice enabled gets `clanNotice.htm` as a popup, newlines folded to
/// `<br>` exactly as Java does.
pub(in crate::game_loop) fn show_clan_notice_at_login(
    world: &mut World,
    client_id: u32,
    object_id: i32,
) {
    let notice = clan_of(world, object_id)
        .and_then(|clan_id| world.clan_notices.get(&clan_id).cloned())
        .and_then(|(enabled, text)| enabled.then_some(text));
    let Some(text) = notice else {
        // Java's `else if (Config.SERVER_NEWS)`: the news page is the
        // *alternative* to a clan notice, so a player whose clan has one set
        // never sees the news however the key is configured.
        show_server_news(world, client_id, object_id);
        return;
    };
    let Some(clan_id) = clan_of(world, object_id) else {
        return;
    };
    let clan_name = clan_name_or_empty(world, clan_id);
    let Some(html) = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/clanNotice.htm", world.data.root),
    ) else {
        return;
    };
    // `Clan.getNotice()`: the text goes through the bypass check and the tag
    // strip before it reaches the popup, so a notice cannot carry markup.
    let text = crate::game_loop::clans::announce::sanitised_notice(&text);
    let html = html.replace("%clan_name%", &clan_name).replace(
        "%notice_text%",
        &text.replace("\r\n", "<br>").replace('\n', "<br>"),
    );
    // `notice.disableValidation()`: the notice text is the clan's, so none of
    // its actions are recorded.
    crate::game_loop::helpers::send_html_unvalidated(
        world,
        client_id,
        server_packets::npc_html_message(0, &html),
    );
}

/// `EnterWorld`'s `Config.SERVER_NEWS` branch: `html/servnews.htm`, shown only
/// to a player with no clan notice waiting.
fn show_server_news(world: &World, client_id: u32, object_id: i32) {
    if !world.cfg.general.show_server_news {
        return;
    }
    let Some(html) = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/servnews.htm", world.data.root),
    ) else {
        // Java's `if (serverNews != null)` — a missing file is silent.
        return;
    };
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `Player.restore`: `z = GeoEngine.getHeight(x, y, rset.getInt("z"))`, the
/// stored height put on the geodata before the character is placed.
pub(crate) fn snap_restored_z(world: &World, chr: &mut crate::model::char_data::CharData) {
    chr.z = world.geo.get_height(chr.x, chr.y, chr.z);
}

/// Spawn into the world registry (Java `World.addObject` at EnterWorld).
///
/// Takes the whole `World`, not just the store, so the new player lands in
/// `World.player_regions` in the same step it lands in the ECS — an entity
/// spawned without its index entry is invisible to every broadcast.
pub(crate) fn spawn_into(bundle: PlayerData, world: &mut World) {
    let object_id = bundle.player.object_id;
    let region = bundle.region.0;
    world.objects.spawn(
        bundle.player.object_id,
        (
            bundle.player,
            (
                bundle.position,
                bundle.region,
                bundle.vitals,
                bundle.player_vitals,
                bundle.base_stats,
                bundle.speeds,
                bundle.collision,
                bundle.combat,
            ),
            (
                bundle.inventory,
                bundle.skills,
                bundle.shortcuts,
                bundle.macros,
                bundle.friends,
                bundle.quests,
                AttackState::default(),
                TargetRef::default(),
                ClientPos::default(),
                bundle.buffs,
                bundle.stat_modifiers,
                (bundle.reuses, bundle.item_reuses),
                crate::model::components::space::ZoneFlags::default(),
                (bundle.expertise_penalty, bundle.weight_penalty),
                crate::model::components::combat::PvpState::default(),
            ),
            (
                bundle.warehouse,
                bundle.freight,
                crate::model::components::skills::ClanSkills::default(),
                crate::model::components::skills::OptionSkills::default(),
                crate::model::components::skills::OptionTriggers::default(),
                bundle.skill_enchants,
                bundle.henna,
                (bundle.recipe_book, bundle.class_bank),
                bundle.variables,
                bundle.daily_missions,
                bundle.account_variables,
                (bundle.friend_memos, bundle.contacts, bundle.premium_items),
                bundle.pets,
                bundle.pet_inventory,
                (bundle.summons, bundle.summon_effects),
            ),
        ),
    );
    world.index_player(object_id, region);
}
