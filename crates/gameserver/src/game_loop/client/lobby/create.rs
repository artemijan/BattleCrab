//! Character creation: the name check, `CharacterCreate` and the template's
//! starting items and shortcuts.

use crate::game_loop::helpers::send_to_client;
use commons::number::ToNumber;

use super::INTRO_VIDEO_VAR;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use db::NewCharacter;
use network::client_packets as cp;
use network::client_packets::session::CharacterCreate;
use network::server_packets;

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
///
/// Deliberate difference: Java lists every race whatever
/// `Custom/AllowedPlayerRaces.ini` says. Here a race that is off is left out,
/// and our client shows only the races and classes of this list.
pub(crate) fn handle_new_character(world: &mut World, client_id: u32) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let templates: Vec<_> = data::player_template::CREATABLE_CLASSES
        .iter()
        .filter(|(_, race, _)| world.cfg.allowed_races.allows(race.ordinal()))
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
    use network::server_packets::char_create_fail as fail;

    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InLobby(_))
    ) {
        return;
    }
    let Some(pkt) = CharacterCreate::read(body) else {
        return;
    };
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
        data::player_template::balthus_race(pkt.class_id, pkt.race)
    } else {
        data::player_template::creatable_race(pkt.class_id)
    };
    let Some(race) = race else {
        return refuse(world, account, pkt.name);
    };
    // `Custom/AllowedPlayerRaces.ini` — Java's per-race `switch` in
    // `CharacterCreate`, each arm sending `REASON_CREATION_FAILED`. It
    // switches on the race the client sent, and its Ertheia arm also refuses
    // a male character. The dist turns Kamael and Ertheia off.
    //
    // J, fixed: the race of the class is asked too. The character gets that one,
    // so a client that names another race would create a closed one.
    let ertheia = data::enums::Race::Ertheia.ordinal();
    let races = [pkt.race, race.ordinal()];
    if races.iter().any(|&r| !world.cfg.allowed_races.allows(r))
        || (races.contains(&ertheia) && !pkt.is_female)
    {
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
            .get(world.roll_index(template.creation_points.len()))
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
    let no_mods = data::model::components::stats::StatModifiers::default();
    let stats = data::model::components::stats::BaseStats::from_template(template);
    let max_hp =
        data::model::max_vitals::calc_max_hp(&world.data, template, &stats, level, None, &no_mods)
            .to_i32();
    let max_mana =
        data::model::max_vitals::calc_max_mp(&world.data, template, &stats, level, None, &no_mods)
            .to_i32();
    // Initial skills for the class (Java: getAvailableSkills at its level).
    let skills = world.data.skill_trees.initial_skills(pkt.class_id);
    let items = resolve_initial_items(world, pkt.class_id);
    let (shortcuts, macros) = resolve_initial_shortcuts(world, pkt.class_id, &skills);
    let data = NewCharacter {
        account,
        name: pkt.name,
        race: race.ordinal(),
        class_id: pkt.class_id,
        sex: i32::from(pkt.is_female),
        face: pkt.face,
        hair_style: pkt.hair_style,
        hair_color: pkt.hair_color,
        x: spawn.0,
        y: spawn.1,
        z: spawn.2,
        level,
        exp: world.data.experience.exp_for_level(level),
        max_hp,
        max_mp: max_mana,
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
                .min(data::model::MAX_VITALITY_POINTS)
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
    use data::item_data;
    use data::model::inventory::Inventory;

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
                data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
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
) -> (Vec<db::NewShortcut>, Vec<data::model::shortcut::Macro>) {
    use data::model::shortcut::ShortcutType;
    let data = &world.data.initial_shortcuts;
    let mut shortcuts = Vec::new();
    let mut macros: Vec<data::model::shortcut::Macro> = Vec::new();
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
