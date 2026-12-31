use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::helpers::send_to_client as send;
use crate::game_loop::world::World;
use data::model::components::player::{Macros, Shortcuts};
use data::model::shortcut::{MacroUpdateType, Shortcut, ShortcutType};
use network::client_packets as cp;
use network::server_packets::{self, sm_ids, system_message_with};

fn panel_owner(world: &World, client_id: u32, page: i32) -> Option<i32> {
    if !(0..=19).contains(&page) {
        return None;
    }
    crate::game_loop::helpers::player_of(world, client_id)
}

/// The echo and the `SkillList` are sent even when the panel rejected the slot.
pub(crate) fn handle_request_short_cut_reg(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::shortcuts::RequestShortCutReg::read(body) else {
        return;
    };
    let Some(object_id) = panel_owner(world, client_id, pkt.page) else {
        return;
    };

    let mut sc = Shortcut {
        slot: pkt.slot,
        page: pkt.page,
        kind: pkt.kind,
        id: pkt.id,
        level: pkt.level,
        sub_level: pkt.sub_level,
        character_type: pkt.character_type,
        shared_reuse_group: -1,
    };
    let mut store = true;
    if sc.kind == ShortcutType::Item {
        let item_id = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(sc.id).map(|i| i.item_id));
        match item_id {
            Some(item_id) => {
                sc.shared_reuse_group = world
                    .data
                    .item_data
                    .get(item_id)
                    .map_or(0, |t| t.shared_reuse_group);
            }
            None => store = false,
        }
    }
    if store && let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&object_id) {
        shortcuts.put(sc);
    }

    send(
        world,
        client_id,
        server_packets::shortcut_register(
            &sc,
            crate::game_loop::items::appearance::player_shortcut_item_tail(world, object_id),
        ),
    );
    refresh_skill_list(world, object_id);
}

pub(crate) fn handle_request_short_cut_del(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::shortcuts::RequestShortCutDel::read(body) else {
        return;
    };
    let Some(object_id) = panel_owner(world, client_id, pkt.page) else {
        return;
    };
    delete_shortcut(world, client_id, object_id, pkt.slot, pkt.page, None);
}

/// An item slot holding a shot disarms its auto-use first, and every shot still
/// armed is lit again after the panel. `gone_item_id` names the item when it
/// has already left the bag.
pub(in crate::game_loop) fn delete_shortcut(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    slot: i32,
    page: i32,
    gone_item_id: Option<i32>,
) {
    let removed = world
        .objects
        .get_component_mut::<Shortcuts>(&object_id)
        .and_then(|shortcuts| shortcuts.remove(slot, page));
    let Some(old) = removed else {
        return;
    };
    if old.kind == ShortcutType::Item {
        let shot_item = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&object_id)
            .and_then(|inv| inv.by_object_id(old.id).map(|i| i.item_id))
            .or(gone_item_id)
            .filter(|&item_id| {
                world.data.item_data.get(item_id).is_some_and(|t| {
                    t.etc_item_type == data::item_data::kinds::EtcItemType::Soulshot
                })
            });
        if let Some(item_id) = shot_item
            && crate::game_loop::items::remove_auto_shot(world, object_id, item_id)
        {
            send(
                world,
                client_id,
                server_packets::ex_auto_soul_shot(item_id, false, 0),
            );
        }
    }
    if let Some(shortcuts) = world.objects.get_component::<Shortcuts>(&object_id) {
        send(
            world,
            client_id,
            server_packets::shortcut_init(
                shortcuts,
                crate::game_loop::items::appearance::player_shortcut_item_tail(world, object_id),
            ),
        );
    }
    for shot_id in crate::game_loop::items::auto_shots(world, object_id) {
        send(
            world,
            client_id,
            server_packets::ex_auto_soul_shot(shot_id, true, 0),
        );
    }
}

pub(crate) fn remove_item_from_shortcut(
    world: &mut World,
    object_id: i32,
    item_object_id: i32,
    item_id: i32,
) {
    let Some((slot, page)) = world
        .objects
        .get_component::<Shortcuts>(&object_id)
        .and_then(|s| {
            s.0.values()
                .find(|sc| sc.kind == ShortcutType::Item && sc.id == item_object_id)
                .map(|sc| (sc.slot, sc.page))
        })
    else {
        return;
    };
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) else {
        if let Some(s) = world.objects.get_component_mut::<Shortcuts>(&object_id) {
            s.remove(slot, page);
        }
        return;
    };
    delete_shortcut(world, client_id, object_id, slot, page, Some(item_id));
}

pub(crate) fn handle_request_make_macro(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::shortcuts::RequestMakeMacro::read(body) else {
        return;
    };
    let Some(object_id) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };

    let reject =
        |world: &World, sm_id: i16| send(world, client_id, system_message_with(sm_id, &[]));
    if pkt.macro_.name.is_empty() {
        return reject(world, sm_ids::ENTER_THE_NAME_OF_THE_MACRO);
    }
    if pkt.commands_length > 255 {
        return reject(
            world,
            sm_ids::INVALID_MACRO_REFER_TO_THE_HELP_FILE_FOR_INSTRUCTIONS,
        );
    }
    let macros = world.objects.get_component::<Macros>(&object_id);
    if macros.map_or(0, |m| m.entries.len()) > 48 {
        return reject(world, sm_ids::YOU_MAY_CREATE_UP_TO_48_MACROS);
    }
    // A duplicate name is answered with the enter-the-name message.
    let name_taken = macros.is_some_and(|m| {
        m.entries.iter().any(|other| {
            other.id != pkt.macro_.id && other.name.to_lowercase() == pkt.macro_.name.to_lowercase()
        })
    });
    if name_taken {
        return reject(world, sm_ids::ENTER_THE_NAME_OF_THE_MACRO);
    }
    if pkt.macro_.descr.encode_utf16().count() > 32 {
        return reject(
            world,
            sm_ids::MACRO_DESCRIPTIONS_MAY_CONTAIN_UP_TO_32_CHARACTERS,
        );
    }
    let Some(macros) = world.objects.get_component_mut::<Macros>(&object_id) else {
        return;
    };
    let (id, update) = macros.register(pkt.macro_);
    let Some(registered) = macros.get(id).cloned() else {
        return;
    };
    send(
        world,
        client_id,
        server_packets::send_macro_list(1, Some(&registered), update),
    );
}

pub(crate) fn handle_request_delete_macro(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::shortcuts::RequestDeleteMacro::read(body) else {
        return;
    };
    let Some(object_id) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };

    let removed = world
        .objects
        .get_component_mut::<Macros>(&object_id)
        .and_then(|m| m.delete(pkt.id));

    let slots = world
        .objects
        .get_component::<Shortcuts>(&object_id)
        .map_or_default(|s| s.slots_of_macro(pkt.id));
    for (slot, page) in slots {
        delete_shortcut(world, client_id, object_id, slot, page, None);
    }

    if let Some(removed) = removed {
        send(
            world,
            client_id,
            server_packets::send_macro_list(0, Some(&removed), MacroUpdateType::Delete),
        );
    }
}

pub(crate) fn update_skill_shortcuts(
    world: &mut World,
    object_id: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
) {
    let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&object_id) else {
        return;
    };
    let mut updated = Vec::new();
    for sc in shortcuts.0.values_mut() {
        if sc.kind == ShortcutType::Skill && sc.id == skill_id {
            sc.level = skill_level;
            sc.sub_level = skill_sub_level;
            sc.character_type = 1;
            sc.shared_reuse_group = -1;
            updated.push(*sc);
        }
    }
    if updated.is_empty() {
        return;
    }
    let client_id = crate::game_loop::helpers::client_for_player(world, object_id);
    for sc in updated {
        if let Some(client_id) = client_id {
            send(
                world,
                client_id,
                server_packets::shortcut_register(
                    &sc,
                    crate::game_loop::items::appearance::player_shortcut_item_tail(
                        world, object_id,
                    ),
                ),
            );
        }
    }
}

pub(crate) fn remove_skill_shortcuts(world: &mut World, object_id: i32, skill_id: i32) {
    if (3080..=3259).contains(&skill_id) {
        return;
    }
    let Some(shortcuts) = world.objects.get_component::<Shortcuts>(&object_id) else {
        return;
    };
    let victims: Vec<(i32, i32)> = shortcuts
        .0
        .values()
        .filter(|sc| sc.kind == ShortcutType::Skill && sc.id == skill_id)
        .map(|sc| (sc.slot, sc.page))
        .collect();
    if victims.is_empty() {
        return;
    }
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) else {
        if let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&object_id) {
            for &(slot, page) in &victims {
                shortcuts.remove(slot, page);
            }
        }
        return;
    };
    for (slot, page) in victims {
        delete_shortcut(world, client_id, object_id, slot, page, None);
    }
}

pub(crate) fn send_shortcut_init(world: &World, object_id: i32) {
    if let (Some(client_id), Some(shortcuts)) = (
        crate::game_loop::helpers::client_for_player(world, object_id),
        world.objects.get_component::<Shortcuts>(&object_id),
    ) {
        send(
            world,
            client_id,
            server_packets::shortcut_init(
                shortcuts,
                crate::game_loop::items::appearance::player_shortcut_item_tail(world, object_id),
            ),
        );
    }
}

pub(crate) fn replace_skill_shortcuts(
    world: &mut World,
    object_id: i32,
    from: (i32, i32),
    to: (i32, i32),
) {
    let Some(shortcuts) = world.objects.get_component_mut::<Shortcuts>(&object_id) else {
        return;
    };
    let mut updated = Vec::new();
    for sc in shortcuts.0.values_mut() {
        if sc.kind == ShortcutType::Skill && (sc.id, sc.level) == from {
            (sc.id, sc.level) = to;
            updated.push(*sc);
        }
    }
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) else {
        return;
    };
    for sc in updated {
        send(
            world,
            client_id,
            server_packets::shortcut_register(
                &sc,
                crate::game_loop::items::appearance::player_shortcut_item_tail(world, object_id),
            ),
        );
    }
}
