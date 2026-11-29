//! Lobby / character-management handlers: the AuthLogin → EnterWorld stretch
//! (character list, name check, create/delete/restore/select).

use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_to_client;
use tracing::info;

use crate::db::{self, NewCharacter};
use crate::enums::Race;
use crate::loginlink::LoginLinkCommand;
use crate::network::client_packets as cp;
use crate::network::client_packets::session::{AuthLogin, CharacterCreate};
use crate::network::server_packets;
use crate::session::{ClientSession, SessionKey};
use crate::world::{WaitingClient, World};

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
    let valid = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric());
    if !valid {
        send_to_client(
            world,
            client_id,
            server_packets::ex_is_char_name_creatable(4),
        );
        return;
    }
    // A fake player's name already exists. Java checks it after the
    // database, with the same answer, and before the length.
    if crate::game_loop::npc::fake_player::proper_name(world, &name).is_some() {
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

/// Port of `NewCharacter.runImpl`: offer the creatable templates that exist.
pub(crate) fn handle_new_character(world: &mut World, client_id: u32) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let templates: Vec<_> = crate::data::player_template::NEW_CHARACTER_CLASSES
        .iter()
        .filter_map(|&class_id| {
            let t = world.data.player_templates.get(class_id)?;
            Some((class_id, t.race()?, t))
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
    // Java `Util.isAlphaNumeric` uses `Character.isLetterOrDigit` (Unicode).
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
    let name_ok = (1..=16).contains(&pkt.name.chars().count())
        && !pkt.name.is_empty()
        && pkt.name.chars().all(|c| c.is_alphanumeric())
        && !forbidden;
    let send = |world: &World, body: Vec<u8>| {
        send_to_client(world, client_id, body);
    };
    if pkt.name.chars().count() < 1 || pkt.name.chars().count() > 16 {
        return send(world, fail(3));
    }
    // A fake player's name is taken (`FakePlayerData.getProperName`).
    if !name_ok || crate::game_loop::npc::fake_player::proper_name(world, &pkt.name).is_some() {
        return send(world, fail(4));
    }
    if !(0..=4).contains(&pkt.face)
        || pkt.hair_style < 0
        || (!pkt.is_female && pkt.hair_style > 8)
        || (pkt.is_female && pkt.hair_style > 11)
        || !(0..=3).contains(&pkt.hair_color)
    {
        return send(world, fail(0));
    }
    // Only a root class with a template; the race is the class's, and the
    // one the client sends is ignored.
    let Some(template) = world.data.player_templates.get(pkt.class_id) else {
        return send(world, fail(0));
    };
    let Some(race) = template
        .race()
        .filter(|_| crate::model::class_names::is_root(pkt.class_id))
    else {
        return send(world, fail(0));
    };
    if !creation_allowed(world, race, &pkt) {
        return send(world, fail(0));
    }
    // `CharacterCreate`: the custom starting location, else the faction
    // system's, else one of the template's creation points at random
    // (`getCreationPoint`).
    let spawn = if world.cfg.starting.custom_location {
        world.cfg.starting.location
    } else if world.cfg.faction.enabled {
        world.cfg.faction.starting_location
    } else {
        let points = &template.creation_points;
        let pick = if points.is_empty() {
            0
        } else {
            world.roll(points.len() as i32) as usize
        };
        points.get(pick).copied().unwrap_or((0, 0, 0))
    };
    let title = if world.cfg.starting.custom_title {
        world.cfg.starting.title.clone()
    } else {
        String::new()
    };
    let account = match world.clients.get(&client_id) {
        Some(ClientSession::InLobby(s)) => s.account().to_string(),
        _ => return,
    };
    // Created character starts at full HP/MP (Java: setCurrentHp(getMaxHp())).
    // No equipped gear yet (initial items are added below, then equipped at
    // enter-world where `from_char` recomputes max with the paperdoll).
    let no_mods = crate::model::components::stats::StatModifiers::default();
    let stats = crate::model::components::stats::BaseStats::from_template(template);
    let max_hp =
        crate::model::max_vitals::calc_max_hp(&world.data, template, &stats, 1, None, &no_mods)
            as i32;
    let max_mp =
        crate::model::max_vitals::calc_max_mp(&world.data, template, &stats, 1, None, &no_mods)
            as i32;
    // `getAvailableSkills(newChar, playerClass, false, true)` at the new
    // character's level 1; a fresh character is never a GM.
    let skills = world.data.skill_trees.initial_skills(
        pkt.class_id,
        1,
        world.cfg.character.auto_learn_divine_inspiration,
        |id| world.data.skill_data.max_level(id),
    );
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
        title,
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
        // `if (ENABLE_FIRST_LOGIN_BUFFS) set(FIRST_LOGIN_BUFF, true)`.
        variables: if world.cfg.character.enable_first_login_buffs {
            vec![(
                crate::scripts::others_small::FIRST_LOGIN_BUFF.to_string(),
                "true".to_string(),
            )]
        } else {
            Vec::new()
        },
    };
    let _ = world
        .db
        .send(db::DbCommand::CreateCharacter { client_id, data });
}

/// `CharacterCreate`'s `switch` on the template race and the class-family
/// flags after it, all `REASON_CREATION_FAILED`: `Custom/AllowedPlayerRaces.ini`
/// can turn off a race or a family, and some families are one sex only.
fn creation_allowed(world: &World, race: Race, pkt: &CharacterCreate) -> bool {
    let cfg = &world.cfg.allowed_races;
    let is = |category: &str| world.data.categories.contains(category, pkt.class_id);
    let female = pkt.is_female;
    let race_ok = cfg.allows(race.ordinal())
        && match race {
            Race::Human => {
                !(female
                    && (is("DEATH_KNIGHT_ALL_CLASS")
                        || is("ASSASSIN_ALL_CLASS")
                        || is("WARG_ALL_CLASS")))
            }
            Race::Elf => !(female && is("DEATH_KNIGHT_ALL_CLASS")),
            Race::DarkElf => {
                !(female && is("DEATH_KNIGHT_ALL_CLASS"))
                    && !(!female && (is("ASSASSIN_ALL_CLASS") || is("BLOOD_ROSE_ALL_CLASS")))
            }
            Race::Orc => !(female && is("VANGUARD_ALL_CLASS")),
            Race::Kamael => !(female && is("SAMURAI_ALL_CLASS")),
            Race::HighElf => {
                !(!female && is("HIGH_ELF_WEAVER"))
                    && !(is("HIGH_ELF_TEMPLAR")
                        && (female || pkt.hair_style != 0 || pkt.hair_color != 0))
            }
            _ => true,
        };
    race_ok
        && [
            (cfg.death_knight, "DEATH_KNIGHT_ALL_CLASS"),
            (cfg.vanguard, "VANGUARD_ALL_CLASS"),
            (cfg.assassin, "ASSASSIN_ALL_CLASS"),
            (cfg.warg, "WARG_ALL_CLASS"),
            (cfg.blood_rose, "BLOOD_ROSE_ALL_CLASS"),
            (cfg.samurai, "SAMURAI_ALL_CLASS"),
        ]
        .iter()
        .all(|&(allowed, family)| allowed || !is(family))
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

/// Port of `CharacterDelete.runImpl`: mark the slot's character for deletion.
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
    let Some(chr) = s.char_at(slot) else {
        // Java answers every failure with `CharDeleteFail` and then resends
        // the character list.
        s.send(server_packets::char_delete_fail(1)); // UNKNOWN
        let account = s.account().to_string();
        let _ = world
            .db
            .send(db::DbCommand::LoadCharacters { client_id, account });
        return;
    };
    let (char_id, account, char_name) = (chr.object_id, s.account().to_string(), chr.name.clone());
    // `MailManager.getMailsInProgress(objectId) > 0` → `CharacterDeleteFailType.MAIL`.
    // (Mentoring and the commission have no producer here; the clan arm of
    // `markToDeleteChar` keys a clan lookup on the class id and never matches.)
    if crate::game_loop::mail::mails_in_progress(world, char_id) > 0 {
        s.send(server_packets::char_delete_fail(8)); // MAIL
        let _ = world
            .db
            .send(db::DbCommand::LoadCharacters { client_id, account });
        return;
    }
    s.send(server_packets::char_delete_success());
    crate::game_loop::mail::on_character_deleted(world, &char_name);
    if world.delete_days == 0 {
        let _ = world.db.send(db::DbCommand::DeleteCharacter { char_id });
        let _ = world
            .db
            .send(db::DbCommand::LoadCharacters { client_id, account });
    } else {
        let delete_time = commons::util::now_millis() + world.delete_days as i64 * 86_400_000;
        let _ = world.db.send(db::DbCommand::MarkDelete {
            client_id,
            account,
            char_id,
            delete_time,
        });
    }
}

/// Port of `CharacterRestore.runImpl`: clear the deletion timer.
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
    let Some(chr) = s.char_at(slot) else { return };
    let (char_id, account) = (chr.object_id, s.account().to_string());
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
    // The second password, after the flood gate.
    if super::secondary_auth::blocks_character_select(world, client_id) {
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
    let play_ok1 = s.play_ok1();
    // "Disconnect offline trader": the character may still stand in the world
    // as an offline shop or player; it leaves before anything else is
    // checked, whether or not this login goes on.
    let evicted = crate::game_loop::automation::offline_play::evict_on_select(world, chr.object_id);
    // Java `CharacterSelect`'s ban gate (G31): a BAN on the chosen char id /
    // account / IP / HWID refuses entry — Java `client.close(ServerClose)`:
    // the packet goes out and dropping the session closes the socket.
    let hwid = world.hwids.get(&client_id).map(|h| h.mac_address.clone());
    if crate::game_loop::moderation::punishment::is_banned(
        world,
        chr.object_id,
        &account,
        &ip,
        hwid.as_deref(),
    ) {
        info!(
            "GameLoop: refused banned character '{}' (account {account}) at select.",
            chr.name
        );
        if let Some(session) = world.clients.remove(&client_id) {
            session.send(server_packets::server_close());
        }
        return;
    }
    // "Selected character is banned (compatibility with previous versions)".
    if chr.access_level < 0 {
        if let Some(session) = world.clients.remove(&client_id) {
            session.send(server_packets::server_close());
        }
        return;
    }
    // The per-IP caps, for access levels below 100: the premium offline-play
    // cap, tried against the character just taken out of the world (see
    // `automation::offline_play`), then `DUALBOX_CHECK_MAX_PLAYERS_PER_IP` —
    // `AntiFeedManager.tryAddClient(GAME_ID, …)`: only so many characters from
    // one address may be *in game* at once. Java answers with
    // `html/mods/IPRestriction.htm` and returns, leaving the player at the
    // character list rather than closing the connection.
    //
    // Like the TvT cap, the in-game count is derived from the live session
    // list rather than kept in a parallel counter — a crashed client cannot
    // leak a slot. Offline players are not counted: `startOfflinePlay` takes
    // them off `GAME_ID`, and one restored at boot never had a client.
    if chr.access_level < 100 {
        let mut refused =
            crate::game_loop::automation::offline_play::premium_cap_refuses(world, evicted, &ip);
        let max_per_ip = world.cfg.dualbox.max_players_per_ip;
        if refused.is_none() && max_per_ip > 0 {
            let allowance = max_per_ip + world.cfg.dualbox.whitelist.get(&ip).copied().unwrap_or(0);
            let in_game = world
                .clients
                .values()
                .filter_map(|cs| match cs {
                    ClientSession::InGame(s) => Some((cs, s.player_object_id())),
                    _ => None,
                })
                .filter(|&(_, oid)| {
                    !crate::game_loop::automation::offline_play::is_offline_play(world, oid)
                })
                .filter(|(cs, _)| cs.addr().ip().to_string() == ip)
                .count();
            if in_game as i32 >= allowance {
                refused = Some(world.cfg.dualbox.limit_shown(Some(&ip), max_per_ip));
            }
        }
        if let Some(limit) = refused {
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
    // The faction system's balance: a character of the side already
    // `BalancePlayerExceedLimit` ahead stays at the character list.
    if world.cfg.faction.enabled && world.cfg.faction.balance_online_players {
        let cfg = &world.cfg.faction;
        let (good, evil) = crate::game_loop::character::faction::counts(world);
        let limit = cfg.balance_player_exceed_limit.max(0) as usize;
        let sides = match chr.faction {
            crate::model::FACTION_GOOD if good >= evil + limit => {
                Some((cfg.good_team_name.clone(), cfg.evil_team_name.clone()))
            }
            crate::model::FACTION_EVIL if evil >= good + limit => {
                Some((cfg.evil_team_name.clone(), cfg.good_team_name.clone()))
            }
            _ => None,
        };
        if let Some((more, less)) = sides {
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
    let mut bundle = crate::model::Player::from_char(&world.data, &chr);
    // `restore`'s `setLang(rset.getString("language"))`.
    bundle.player.lang =
        crate::game_loop::social::lang::resolve(&world.cfg.multilingual, chr.language.as_deref()).0;
    // Java `restoreEffects` (skill-reuse half): re-arm persisted cooldowns off
    // the current game tick before the bundle enters the world.
    bundle.restore_reuses(&chr, world.tick, commons::util::now_millis());
    // `restoreItemReuse`, which `Player.load` runs right after the inventory
    // and warehouse restores.
    crate::game_loop::items::item_reuse::restore(
        &world.data,
        &mut bundle,
        &chr.item_reuses,
        world.tick,
        commons::util::now_millis(),
    );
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
    // A character that logged out in a timed hunting zone comes back outside.
    crate::game_loop::space::timed_hunting::relocate_on_select(world, &mut bundle);
    // `PrisonManager.loadPrisoner`: a prisoner, or a PK sentenced now, comes
    // back at the labyrinth's entrance.
    crate::game_loop::character::prison::load_on_select(
        world,
        client_id,
        &mut bundle,
        chr.prisoner.take(),
    );
    // `Player._isSamurai`: the base class is a Samurai one.
    let samurai = world
        .data
        .categories
        .contains("SAMURAI_ALL_CLASS", chr.base_class_id);
    let selected = server_packets::char_selected(
        &bundle.view(),
        play_ok1,
        crate::game_loop::upkeep::game_time::game_time_minutes(),
        samurai,
    );

    // Transition InLobby → Entering, holding the built Player bundle.
    if let Some(ClientSession::InLobby(s)) = world.clients.remove(&client_id) {
        let s = s.into_entering(bundle);
        s.send(selected);
        info!(
            "GameLoop: client {client_id} selected character '{}'.",
            s.player().player.name
        );
        world
            .clients
            .insert(client_id, ClientSession::Entering(Box::new(s)));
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
fn filter_skills_on_select(world: &World, chr: &mut crate::db::CharData) {
    use crate::model::shortcut::ShortcutType;
    // `Player.onEnterWorld`: `if (!isGM() && DECREASE_SKILL_LEVEL) checkPlayerSkills()`.
    if world.data.admin.is_gm(chr.access_level) {
        return;
    }
    let subs: std::collections::HashMap<i32, i32> = chr
        .skills
        .iter()
        .filter(|&&(_, _, sub)| sub > 0)
        .map(|&(id, _, sub)| (id, sub))
        .collect();
    let mut skills: std::collections::HashMap<i32, i32> =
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
pub(crate) fn handle_enter_world(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(ClientSession::Entering(s)) = world.clients.remove(&client_id) else {
        // Not in the entering state; ignore (Java gates by ENTERING).
        if let Some(cs) = world.clients.remove(&client_id) {
            world.clients.insert(client_id, cs);
        }
        return;
    };
    let (mut session, mut bundle) = s.into_ingame();
    // `readImpl`'s route trace — five hops of four unsigned bytes — goes to
    // the login server (`sendClientTracert`, the `accounts` hop columns) and
    // stays on the connection (`setClientTracert`) for `//tracert` and
    // `//strict_find_dualbox`. A body short of the twenty bytes reads the
    // missing ones as 0.
    let mut trace = [[0u8; 4]; 5];
    for (i, b) in body.iter().take(20).enumerate() {
        trace[i / 4][i % 4] = *b;
    }
    let hops = trace.map(|h| format!("{}.{}.{}.{}", h[0], h[1], h[2], h[3]));
    let _ = world
        .login
        .link
        .send(crate::loginlink::LoginLinkCommand::PlayerTracert {
            account: bundle.player.account.clone(),
            hops,
        });
    world.client_traces.insert(client_id, trace);
    // From here `client.getPlayer()` answers, and with it the player's
    // language every packet is written in.
    session.recipient = crate::data::localisation::Recipient::of(
        bundle.player.lang.as_deref(),
        &world.localisations,
    );
    // `new HuntPass(player)`: the season's end, computed as a character loads.
    crate::game_loop::character::hunt_pass::on_load(world);
    // Clan-leader flag comes from the live clan table (Java reads it off
    // the restored `Clan` object) — fix it before the first UserInfo.
    if let Some(clan) = world.clans.get(&bundle.player.clan_id) {
        bundle.player.clan_leader = clan.leader_id == bundle.player.object_id;
        bundle.player.pledge_class = clan.pledge_class_of(bundle.player.object_id);
    } else {
        bundle.player.clan_leader = false;
        bundle.player.pledge_class = 0;
    }

    // `Player.rewardSkills` on char-load: grant any reachable skills the book
    // is missing (autoGet always; with `AutoLearnSkills`, every reachable class
    // skill). Runs before the skill/shortcut burst below so both reflect the
    // grants. The player isn't in `world.objects` yet, so we apply to `bundle`.
    let learned = {
        let granted = crate::game_loop::death::reward_skill_grants(
            &world.data,
            &world.cfg.character,
            bundle.player.class_id,
            bundle.player.level,
            &bundle.skills.0,
            None,
            bundle.player.is_gm(&world.data),
        );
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
        granted
            .iter()
            .map(|&(id, _)| id)
            .collect::<std::collections::HashSet<_>>()
            .len()
    };

    // Delevel skill corrections already ran at character select
    // (`filter_skills_on_select`), so `bundle` carries the filtered skills and
    // already-correct passive stats — nothing to redo here.

    // `new ShortcutInit(player)` → `restoreAutoShortcutVisual()`, for the
    // panel sent below.
    crate::game_loop::automation::auto_shortcuts::apply_auto_shortcut_visual(
        &mut bundle.shortcuts,
        &bundle.variables,
        &bundle.skills,
        &bundle.inventory,
    );
    // `onPlayerEnter`'s `ON_PLAYER_LOGIN`, for the daily missions: before
    // the burst, which carries their list.
    crate::game_loop::character::daily_missions::on_login(
        &world.data,
        &mut bundle.daily_missions,
        commons::util::now_millis(),
    );
    let mut view = bundle.view();
    view.mercenary_name = crate::game_loop::siege::castle_war::shown_mercenary_name_with(
        world,
        bundle.player.object_id,
        &bundle.player.name,
        &bundle.variables,
    );
    let player = &bundle.player;
    let name = player.name.clone();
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
    session.send(ew::ex_enter_world(
        (commons::util::now_millis() / 1000) as i32,
        world.cfg.character.max_free_teleport_level,
    ));
    // Unlock optional client UI windows, such as the Damage Meter.
    if world.cfg.client_ui.flags != 0 {
        session.send(crate::network::server_packets::ex_ui_features(
            world.cfg.client_ui.flags,
        ));
    }
    // `EnterWorld`: the vitality block only goes out when the system is on.
    // The player isn't in the world store yet (the bundle still owns them), so
    // the bonus is computed here rather than through `vitality::`.
    if world.cfg.character.enable_vitality {
        let bonus = if player.vitality_points > 0 {
            world.cfg.rates.rate_vitality_exp_multiplier
        } else {
            1.0
        };
        let items_used = bundle
            .variables
            .get_int(crate::model::components::player::VITALITY_ITEMS_USED, 0);
        session.send(ew::ex_vitality_effect_info(
            player,
            bonus,
            items_used,
            world.cfg.rates.vitality_max_items_allowed,
        ));
    }
    if world.cfg.magic_lamp.enabled {
        session.send(crate::game_loop::character::magic_lamp::info_packet(
            &bundle.variables,
            &bundle.stat_modifiers,
        ));
    }
    // `EnterWorld`'s `ExCraftInfo`, after the vitality and magic lamp ones.
    if world.cfg.random_craft.enabled {
        let rc = &bundle.random_craft;
        session.send(server_packets::ex_craft_info(
            rc.full_points,
            rc.points,
            rc.sayha_roll,
        ));
    }
    if world.cfg.hunt_pass.enabled {
        session.send(server_packets::hunt_pass_simple_info(&bundle.hunt_pass));
    }
    // Then `ExSteadyBoxUiInit`.
    if world.cfg.achievement_box.enabled {
        session.send(
            crate::game_loop::character::achievement_box::ui_init_packet(
                world,
                &bundle.achievement_box,
                commons::util::now_millis(),
            ),
        );
    }
    // The character's saved key layout rides the enter-world burst, like Java's
    // `ExUISetting` there (it reads the same player variable).
    let key_mapping = crate::game_loop::client::settings::decode_key_mapping(
        bundle
            .variables
            .0
            .get(crate::model::components::player::UI_KEY_MAPPING)
            .map(String::as_str),
    );
    session.send(server_packets::ex_ui_setting(&key_mapping));
    // `MacroList.sendAllMacros` — one packet per stored macro (or one empty
    // LIST packet), in Java's position before the bookmark/item lists.
    for pkt in server_packets::send_all_macros(&bundle.macros) {
        session.send(pkt);
    }
    session.send(ew::ex_get_bookmark_info());
    for pkt in ew::item_lists(&bundle.inventory, data) {
        session.send(pkt);
    }
    session.send(server_packets::shortcut_init(
        &bundle.shortcuts,
        &bundle.inventory,
    ));
    session.send(ew::ex_basic_action_list(data));
    // Java `EnterWorld` sends `HennaInfo` here, inside the burst and ahead of
    // the welcome message — with the player's real worn dyes (their stat bonus
    // is already folded into the UserInfo above).
    session.send(crate::game_loop::character::henna::henna_info_packet(
        &world.data,
        crate::game_loop::helpers::class_level(world, player.class_id),
        crate::game_loop::character::henna::available_slots_for(Some(view.mods)),
        &bundle.henna,
    ));
    // Clan skills aren't applied yet (the clan login hook runs after the player
    // is registered and re-sends the merged list) → empty clan set here. Option
    // skills are empty for the same reason: `apply_item_options` and
    // `ensoul::apply_equipped` run off the equip pass, which likewise re-sends
    // the list once it has granted them.
    session.send(ew::skill_list(
        &bundle.skills,
        &bundle.skill_enchants,
        &crate::model::components::skills::ClanSkills::default(),
        &crate::model::components::skills::OptionSkills::default(),
        // No `ReplaceSkillBySkill` swap is on before the passives pump.
        &crate::model::components::skills::ReplacedSkills::default(),
        // No clan skill is on the list yet.
        false,
        0,
        data,
    ));
    session.send(ew::acquire_skill_list(
        player,
        &bundle.skills,
        None,
        data,
        world.cfg.character.maximum_player_level,
    ));
    // Initial burst carries 0 charges/souls; a fresh login never has Force
    // or souls built up.
    session.send(ew::etc_status_update(0, (0, 0), 0, false));
    session.send(ew::ex_pledge_waiting_list_alarm());
    session.send(ew::ex_subjob_info(player, ew::SUBJOB_NO_CHANGES));
    // The character is not in the entity store yet, so the bar is built from
    // the loaded bundle's CON and modifiers.
    let max_load =
        crate::game_loop::stats::weight::max_load_of(world, view.base.con, Some(view.mods));
    session.send(ew::ex_user_info_inven_weight(
        player.object_id,
        &bundle.inventory,
        data,
        max_load,
    ));
    session.send(ew::ex_adena_inven_count(&bundle.inventory));
    use crate::model::components::player::{HONOR_COINS, PURGE_LAST_CATEGORY};
    session.send(ew::ex_bloody_coin_count(
        bundle.inventory.count_of(crate::data::item_data::LCOIN_ID),
    ));
    let honor_coins = bundle
        .variables
        .0
        .get(HONOR_COINS)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    session.send(ew::ex_pledge_coin_info(honor_coins));
    session.send(ew::ex_br_premium_state(
        player.object_id,
        crate::game_loop::admin::premium::account_has_premium(
            world,
            crate::game_loop::admin::premium::premium_key(world, &player.account, &player.name),
        ) || crate::game_loop::character::vip::tier_from_account_vars(
            world,
            &bundle.account_variables,
        ) > 0,
    ));
    session.send(server_packets::ex_enchant_challenge_point_info(
        &crate::game_loop::items::enchant::challenge_info_rows(&bundle.challenge_points),
    ));
    session.send(ew::ex_storage_max_count(
        player.race,
        player.is_gm(&world.data),
        &world.cfg.character,
        &bundle.stat_modifiers,
    ));
    session.send(ew::ex_user_info_equip_slot(
        player.object_id,
        &bundle.inventory,
        world.cfg.transmog.enabled,
        crate::game_loop::character::character_style::style_look_of(
            &world.data,
            &bundle.variables,
            &bundle.inventory,
            0,
        ),
    ));
    // Essence `EnterWorld` sends no `QuestList`: its `sendQuestList` is the
    // new-quest notification, which comes with the quest milestone.
    session.send(ew::ex_rotation(player.object_id, bundle.position.heading));
    // `L2FriendList` — the real roster (Java sends it at this spot).
    session.send(crate::game_loop::social::friends::l2_friend_list_packet(
        world,
        &bundle.friends,
    ));
    session.send(server_packets::skill_cool_time(&bundle.reuses, world.tick));
    // `EnterWorld`: the recommendation panel state.
    session.send(server_packets::ex_vote_system_info(
        player.rec_left,
        player.rec_have,
    ));

    session.send(crate::game_loop::olympiad::info_packet(world));

    // Register the player in the world and re-send UserInfo (Java does both).
    session.send(user_info(
        &view,
        data,
        &world.cfg.character,
        crate::game_loop::character::player_info::calculate_relation(world, view.p),
    ));
    // `ExBeautyItemList`, when the race and sex have beauty data.
    if let Some(beauty) = world.data.beauty_shop.get(view.p.race, view.p.is_female) {
        session.send(server_packets::ex_beauty_item_list(beauty));
    }
    // No ExSetCompassZoneCode here: Java's EnterWorld never sends one — the
    // first revalidateZone below pushes the real code (0x08–0x0F). Sending an
    // out-of-range code (e.g. 0) leaves the client in an unknown zone state
    // where it refuses to open the world map.
    session.send(ew::move_to_location(player.object_id, &bundle.position));
    // The daily mission count and list, before the soulshot reset.
    {
        use crate::game_loop::character::daily_missions;
        let who = daily_missions::Who {
            oid: player.object_id,
            class_id: player.class_id,
            level: player.level,
            subclass_active: player.class_index != 0,
            entries: &bundle.daily_missions,
            recent: &world.daily_mission_recent,
        };
        let packets = [
            daily_missions::gettable_packet(world, &who),
            daily_missions::reward_list_packet(world, &who),
        ];
        for p in packets.into_iter().flatten() {
            session.send(p);
        }
    }
    for kind in 0..4 {
        session.send(ew::ex_auto_soul_shot(0, true, kind));
    }
    {
        use crate::game_loop::character::client_settings;
        let raw = bundle
            .variables
            .0
            .get(client_settings::CLIENT_SETTINGS_VAR)
            .map_or("", String::as_str);
        session.send(ew::ex_item_announce_setting(
            client_settings::parse(raw).announce_disabled,
        ));
    }
    // `Player.restoreChatBackground`. Nothing on this dist sets the four
    // variables (`ExChatBackgroundSetting` is not registered), so both go
    // out empty — as Java's do.
    {
        use crate::model::components::player::{
            ACTIVE_CHAT_BACKGROUND, CHAT_BACKGROUND_BLUE, CHAT_BACKGROUND_YELLOW,
            ENABLE_CHAT_BACKGROUND,
        };
        let vars = &bundle.variables;
        session.send(server_packets::ex_chat_background_list(
            vars.get_bool(CHAT_BACKGROUND_YELLOW, false),
            vars.get_bool(CHAT_BACKGROUND_BLUE, false),
        ));
        session.send(server_packets::ex_chat_background_setting_notification(
            vars.get_int(ACTIVE_CHAT_BACKGROUND, 0),
            vars.get_bool(ENABLE_CHAT_BACKGROUND, false),
        ));
    }
    for category in crate::game_loop::character::collections::INFO_CATEGORIES {
        session.send(crate::game_loop::character::collections::info_packet(
            world,
            &bundle.collections,
            category,
        ));
    }
    session.send(server_packets::ex_collection_active_event(
        data.collections.ids_in_tab(7),
    ));
    session.send(crate::game_loop::character::subjugation::sidebar_packet(
        &bundle.purge,
        bundle.variables.get_int(PURGE_LAST_CATEGORY, 1),
    ));
    if world.cfg.relic_system.enabled {
        session.send(server_packets::ex_relics_list(&bundle.relics.relics));
        session.send(crate::game_loop::character::relics::collection_info_packet(
            world,
            &bundle.relics,
        ));
    }
    session.send(ew::item_deletion_info(
        &world.long_time_events.item_deletion_dates,
    ));
    // `SiegeManager.sendSiegeInfo(player)`.
    for pkt in
        crate::game_loop::siege::castle_war::siege_hud_infos(world, commons::util::now_millis())
    {
        session.send(pkt);
    }
    session.send(ew::abnormal_status_update(
        &crate::model::components::skills::Buffs::default(),
        world.tick,
    ));
    session.send(ew::system_message(ew::SM_WELCOME));
    // `AnnouncementsTable.showAnnouncements`.
    for pkt in crate::game_loop::social::announcements::login_packets(
        world,
        &player.name,
        commons::util::now_millis(),
    ) {
        session.send(pkt);
    }
    if world.cfg.server.server_restart_schedule_enabled
        && world.cfg.server.server_restart_schedule_message
    {
        session.send(crate::network::server_packets::creature_say(
            0,
            crate::enums::ChatType::Battlefield,
            "[SERVER]",
            &format!(
                "Next restart is scheduled at {}.",
                world
                    .shutdown
                    .next_restart_time
                    .as_deref()
                    .unwrap_or("unknown")
            ),
            None,
            None,
        ));
    }
    // `giveAvailableSkills` notice (only the `AutoLearnSkills` path shows it).
    // `sendMessage`, localised by the player's language like any other.
    if world.cfg.character.auto_learn_skills && learned > 0 {
        let text = format!("You have learned {learned} new skills.");
        let text = if world.cfg.multilingual.enable {
            world
                .localisations
                .send_message(player.lang.as_deref(), &text)
        } else {
            text
        };
        session.send(server_packets::system_message_with(
            server_packets::sm_ids::S1_TEXT,
            &[server_packets::SmParam::Text(text)],
        ));
    }

    let object_id = player.object_id;
    let class_id_for_log = player.class_id;
    // Take the persisted buffs off the bundle before it's consumed; they're
    // re-applied below, once the entity exists.
    let pending_buffs = std::mem::take(&mut bundle.pending_buffs);
    let illegal_skills = std::mem::take(&mut bundle.illegal_skills);
    let pending_transmogs = std::mem::take(&mut bundle.pending_transmogs);
    bundle.spawn_into(world);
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
    // `EnterWorld`'s over-enchant sweep, before the protection window so a
    // punished login is still punished.
    enchant::over_enchant_sweep(world, object_id);
    // `EnterWorld`'s `initElementalSpirits`, from level 40 past the first
    // class.
    crate::game_loop::character::elemental_spirits::on_enter_world(world, object_id);
    // `EnterWorld`: with the tutorial on, `sendQuestList()` — the quest
    // window's counts and the first quest to offer.
    if !world.cfg.character.disable_tutorial {
        crate::game_loop::quests::new_quest::send_quest_list(world, object_id);
    }
    // `EnterWorld`: `if (PLAYER_SPAWN_PROTECTION > 0) setSpawnProtection(true)`
    // — the grace period against aggressive monsters, ended by the first
    // deliberate action (`game_loop::spawn_protection`).
    crate::game_loop::combat::spawn_protection::arm(world, object_id);
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    // Java gets its augment bonuses back through the equip listeners:
    // `restoreCharData` re-runs the equip listeners, and
    // `VariationInstance.applyBonus` fires for every item already in a paperdoll
    // slot. This port only ran `apply_item_options` off an actual equip packet,
    // so an augmented weapon worn *through* a relog contributed nothing until
    // the player manually re-equipped it — the stat half included, not just the
    // G15.5 skill half this sits next to.
    crate::game_loop::stats::options::apply_equipped_item_options(world, object_id);
    crate::game_loop::character::collections::apply_bonuses(world, object_id);
    crate::game_loop::character::relics::on_enter_world(world, object_id);
    // `EnterWorld`: the Aden laboratory's restore, skills and combat power.
    crate::game_loop::character::aden_lab::on_enter_world(world, object_id);
    // `applyItemSkills`' soul crystal half; its stats land with the passive
    // pump below.
    crate::game_loop::items::ensoul::apply_equipped(world, object_id);
    // …and its agathion half.
    crate::game_loop::items::agathion::apply_equipped(world, object_id);
    // …and the worn items' own skills, which Java's inventory restore grants
    // through the equip listener before `applyItemSkills` re-gives them.
    crate::game_loop::items::item_skills::apply_equipped(world, object_id);
    // Java `EnterWorld`'s clan-notice popup: an enabled notice greets every
    // member at login (`data/html/clanNotice.htm`).
    show_clan_notice_at_login(world, client_id, object_id);
    // Java `restoreCharData`/`addSkill` also pumps armor-conditioned passives
    // (Spellcraft/Magician's Movement) at enter-world: a robe-wearing mystic
    // logs in with the casting/attack-speed bonus already folded in.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    // `restore`'s first `recalculateStats` runs the delayed pumps too.
    crate::game_loop::stats::stat_pump::request(world, object_id);
    // Java `EnterWorld` → `restoreEffects` (buff half): the buffs the character
    // logged out with come back, each resuming the remaining time it had at
    // logout — offline time doesn't burn buff duration. Runs after the passive
    // pumps so the buff modifiers stack on top of the same base the cast-time
    // path would have seen, and before the spawn broadcast so nearby players
    // get a `CharInfo` that already carries the buffed speed and visuals.
    crate::game_loop::skills::effects::restore_persisted_buffs(world, object_id, &pending_buffs);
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
    // `CharSummonTable.restorePet` — a pet that was out at logout comes back.
    // After `on_enter_world` so the owner is already visible to others when
    // the pet's spawn packets go out.
    crate::game_loop::servitor::restore_pet_on_login(world, object_id);
    crate::game_loop::servitor::restore_servitor_on_login(world, object_id);
    // `EnterWorld`'s auto use restore. Java runs it in the packet burst,
    // after `ExAutoSoulShot`; it needs the spawned player here, so the
    // `ExAutoPlaySettingSend` it sends trails the burst.
    crate::game_loop::automation::auto_shortcuts::restore_auto_shortcuts(world, object_id);
    crate::game_loop::automation::play::restore_auto_settings(world, object_id);
    // `CharSummonTable.restoreGuardians`, always.
    crate::game_loop::skills::guardian::restore_guardians(world, object_id);
    // Java `EnterWorld`'s "old ammunition check".
    crate::game_loop::combat::ranged::unequip_old_ammunition(world, client_id, object_id);
    // Then the mable game's button.
    crate::game_loop::character::mable_game::on_enter_world(world, object_id);
    // Then "World Trade": `WorldExchangeManager.checkPlayerSellAlarm`.
    crate::game_loop::commerce::world_exchange::check_player_sell_alarm(
        world, client_id, object_id,
    );
    // Then "Dual inventory": `restoreDualInventory`.
    crate::game_loop::character::dual_inventory::restore(world, object_id);
    // Then the attendance block.
    crate::game_loop::character::attendance::on_enter_world(world, object_id);
    // "Delayed HWID checks", 5 s out.
    if world.cfg.server.enable_hardware_info {
        let at = world.tick + crate::scheduler::ms_to_ticks(5000);
        world.scheduler.schedule(
            at,
            crate::scheduler::ScheduledTask::DelayedHwidCheck {
                client_id,
                player_object_id: object_id,
            },
        );
    }
    // Java `EnterWorld`, immediately after `spawnMe`: a character who logged
    // out wielding a cursed weapon comes back cursed — transform, skill and the
    // `isCursedWeaponEquipped()` flag every gate reads. Also sweeps a leftover
    // Zariche/Akamanah out of the bag of someone no longer cursed.
    crate::game_loop::items::cursed_weapon::on_enter_world(world, client_id, object_id);
    // `EnterWorld`'s "Remove combat flag before teleporting".
    crate::game_loop::siege::combat_flag::on_leave_or_enter(world, object_id, true);
    // Schedule the first periodic autosave (Java `PlayerAutoSaveTaskManager.add`)
    // one interval out; `game_loop::autosave_tick` flushes and reschedules it.
    let due = world.tick + world.cfg.character.character_data_store_interval_ticks;
    world.player_autosave_due.insert(object_id, due);
    // Java `restore` → `startRecoGiveTask`: the per-player fixed-rate task that
    // hands out recommendations-to-give (10 after 2 h, then 1 hourly).
    crate::game_loop::character::reco::start_reco_give_task(world, object_id);
    // `startOnlineTimeUpdateTask`, right after the recommendation task.
    crate::game_loop::clans::reward::start_online_time_task(world, object_id);
    // Java `EnterWorld` → `player.revalidateZone(true)` — initial zone set +
    // compass code at the spawn point.
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    // "Your friend just logged in" + FriendStatus(ONLINE) to online friends.
    crate::game_loop::social::friends::on_enter_world(world, object_id);
    // Pledge window to the member + online ping to the rest of the clan.
    crate::game_loop::clans::on_enter_world(world, client_id, object_id);
    // `EnterWorld.notifySponsorOrApprentice` — tell the other half of an
    // academy mentorship that their partner is on.
    crate::game_loop::clans::academy::notify_partner_on_login(world, object_id);
    // `updateMercenary`: a castle war mercenary takes the hiring clan again.
    crate::game_loop::siege::castle_war::on_enter_world(world, object_id);
    crate::game_loop::character::pk_penalty::on_enter_world(world, object_id);
    // Re-apply Olympiad hero status to a crowned character.
    crate::game_loop::olympiad::on_enter_world(world, object_id);
    // `EnterWorld`: `player.updatePvpTitleAndColor(false)` — a returning player
    // wears the rung their PvP count already earned, without a broadcast (the
    // enter-world burst carries it).
    pvp::update_pvp_title_and_color(world, object_id, false);
    // Re-apply / lift jail (Java `JailHandler.onPlayerLogin`, G31).
    crate::game_loop::moderation::punishment::on_enter_world(world, client_id, object_id);
    // `calculateStatIncreaseSkills`, which Java asks for right after the
    // burst's `EtcStatusUpdate`; the pass runs a second out either way.
    crate::game_loop::character::status_bonus::calculate_stat_increase_skills(world, object_id);
    // Unread-mail badge + the "you have mail" notice (G30).
    crate::game_loop::mail::on_enter_world(world, object_id);
    // `Custom/ScreenWelcomeMessage.ini`: `ExShowScreenMessage(text, time)`,
    // top center.
    if world.cfg.screen_welcome_message.enabled {
        let cfg = &world.cfg.screen_welcome_message;
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            crate::network::server_packets::ex_show_screen_message(&cfg.text, 2, cfg.time_ms),
        );
    }
    // Then `if (!getPremiumItemList().isEmpty()) ExNotifyPremiumItem`.
    if world
        .objects
        .get_component::<crate::model::components::player::PremiumItems>(&object_id)
        .is_some_and(|p| !p.0.is_empty())
    {
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            crate::network::server_packets::ex_notify_premium_item(),
        );
    }
    // The faction's map, colors and welcome.
    crate::game_loop::character::faction::on_enter_world(world, object_id);
    // `EnterWorld`'s wedding checks.
    crate::game_loop::character::wedding::on_enter_world(world, object_id);
    // The Transmog script's login listener.
    crate::game_loop::character::transmog::on_enter_world(world, object_id, &pending_transmogs);
    // Java `Player.onPlayerEnter` → `ON_PLAYER_LOGIN` listeners.
    crate::game_loop::quests::notify_login(world, client_id, object_id);
    // `VipManager`'s load listener and the login one it adds.
    crate::game_loop::character::vip::on_enter_world(world, object_id);
    // `UniqueGachaManager`'s login listener, once it has started.
    crate::game_loop::events::unique_gacha::on_enter_world(world, object_id);
    // The Balok script's login listener.
    crate::game_loop::npc::bosses::balok::on_enter_world(world, object_id);
    // The Leona's Dungeon and Letter Collector scripts' login listeners.
    crate::game_loop::events::leonas_dungeon::on_enter_world(world, object_id);
    crate::game_loop::events::letter_collector::on_enter_world(world, object_id);
    // The `OfflinePlay` handler's login listener, with `EnterWorld`'s
    // `removePlayer(OFFLINE_PLAY, player)` (nothing reads the count between
    // the two).
    crate::game_loop::automation::offline_play::on_enter_world(world, client_id);
    crate::game_loop::siege::orc_fortress::on_enter_world(
        world,
        object_id,
        commons::util::now_millis(),
    );
    // `EnterWorld`'s `getMissionLevelProgress()`.
    crate::game_loop::character::mission_level::on_enter_world(world, object_id);
    // `EnterWorld`'s class point pool restore.
    crate::game_loop::character::class_points::on_enter_world(world, object_id);
    // The `SecondClassChange` / `ThirdClassChange` login listeners.
    crate::game_loop::character::class_change::notify_transfer_alarm(world, object_id);
    // Java `EnterWorld`'s `onTransaction(player, true, false)`: this character
    // is back for real, so whatever offline-shop rows it left behind go away.
    crate::game_loop::commerce::offline_trade::on_enter_world(world, object_id);
    // "Check if expoff is enabled." — the variable itself is what the exp
    // path reads, so only the reminder is left to send.
    if crate::game_loop::social::chat::exp_gain_off(world, object_id) {
        crate::game_loop::helpers::send_message(world, client_id, "Experience gain is disabled.");
    }
    // `PcCafePointsManager.run(player)` — arm the retail-like PA-point timer.
    crate::game_loop::character::pc_cafe::on_enter_world(world, object_id);
    // Java `EnterWorld`'s inventory sweep: an expired time-limited item ends
    // (the warehouse's too), and every *worn* shadow item spends a
    // point of mana on login and re-arms its 60 s beat, so a shadow weapon
    // can't be parked at the character screen to make it last forever.
    crate::game_loop::items::item_lifetime::on_enter_world(world, client_id, object_id);
    item_mana::on_enter_world(world, object_id);

    // Java `EnterWorld`: a character that logged out dead comes back dead —
    // re-open the death dialog.
    if is_dead(world, object_id) {
        // Java re-sends the same `Die` the death itself built, so a character
        // who logged out dead comes back to the *same* restart buttons.
        let opts = crate::game_loop::death::die_options(world, object_id);
        send_to_client(world, client_id, server_packets::die(object_id, opts));
    }

    // "Remove variable used by hunting zone system."
    crate::game_loop::helpers::unset_player_var(
        world,
        object_id,
        crate::model::components::player::LAST_HUNTING_ZONE_ID,
    );

    // "EnterWorld has finished."
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
    {
        p.entered_world = true;
    }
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
    super::secondary_auth::on_account_set(world, client_id, &account);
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
    // `isNoticeEnabled`, then the text through `getNotice`'s tag strip.
    let notice = clan_of(world, object_id)
        .filter(|clan_id| world.clan_notices.get(clan_id).is_some_and(|(e, _)| *e))
        .map(|clan_id| crate::game_loop::clans::pledge_v3::clan_notice(world, clan_id));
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
    let Some(html) = crate::data::htm_cache::read_htm_for(
        world,
        object_id,
        format!("{}data/html/clanNotice.htm", world.data.root),
    ) else {
        return;
    };
    let html = html.replace("%clan_name%", &clan_name).replace(
        "%notice_text%",
        &text.replace("\r\n", "<br>").replace('\n', "<br>"),
    );
    // Java `notice.disableValidation()`: the notice's own text is the clan
    // leader's, so none of its actions are trusted.
    crate::game_loop::client::html_actions::send_unvalidated(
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
    let Some(html) = crate::data::htm_cache::read_htm_for(
        world,
        object_id,
        format!("{}data/html/servnews.htm", world.data.root),
    ) else {
        // Java's `if (serverNews != null)` — a missing file is silent.
        return;
    };
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}
