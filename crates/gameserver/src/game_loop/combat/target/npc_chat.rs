use super::attackable::{can_interact, is_auto_attackable};
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::npc::teleporter;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model;
use data::model::{components, npc};
use network::server_packets;

pub(crate) fn interact_with_npc(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
) -> bool {
    if world
        .objects
        .get_component::<model::Player>(&object_id)
        .is_none()
    {
        return false;
    }
    if crate::game_loop::servitor::owner_of(world, npc_object_id) == Some(object_id) {
        let is_pet = world
            .objects
            .has_component::<components::summons::PetOf>(&npc_object_id);
        if is_pet
            && !crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
        {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
            return false;
        }
        let summon_type = i32::from(crate::game_loop::servitor::summon_type(
            world,
            npc_object_id,
        ));
        helpers::send_to_client(
            world,
            client_id,
            server_packets::pet_status_show(summon_type, npc_object_id),
        );
        crate::game_loop::space::position::requests::update_not_move_until(world, object_id);
        if !is_pet {
            helpers::send_action_failed(world, client_id);
        }
        (world.script_hooks.on_summon_talk)(world, npc_object_id);
        return false;
    }
    if let Some(owner) = crate::game_loop::servitor::owner_of(world, npc_object_id) {
        let is_pet = world
            .objects
            .has_component::<components::summons::PetOf>(&npc_object_id);
        if pvp::is_player_auto_attackable(world, object_id, owner) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if is_pet {
            if crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
            {
                crate::game_loop::space::position::requests::update_not_move_until(
                    world, object_id,
                );
            } else {
                crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
            }
        } else {
            helpers::send_action_failed(world, client_id);
            if crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
            {
                crate::game_loop::space::position::requests::update_not_move_until(
                    world, object_id,
                );
            }
            crate::game_loop::combat::start_follow_intent(world, object_id, npc_object_id);
        }
        return false;
    }
    if world.objects.has_component::<model::Player>(&npc_object_id) {
        helpers::send_action_failed(world, client_id);
        if crate::game_loop::commerce::private_store::sell::is_store_owner(world, npc_object_id) {
            crate::game_loop::commerce::private_store::sell::open_buyer_view(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if crate::game_loop::commerce::private_store::buy::is_buy_store_owner(
            world,
            npc_object_id,
        ) {
            crate::game_loop::commerce::private_store::buy::open_seller_view(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else if crate::game_loop::commerce::crafting::is_manufacture_owner(world, npc_object_id) {
            crate::game_loop::commerce::crafting::open_sell_list(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        return false;
    }
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_object_id) else {
        return false;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    if t.type_name == "Block" {
        helpers::send_action_failed(world, client_id);
        return false;
    }
    if matches!(t.type_name.as_str(), "TamedBeast" | "SiegeFlag") {
        let z_ok = positions_of(world, object_id, npc_object_id)
            .is_some_and(|(a, b)| (a.z - b.z).abs() < 100);
        if z_ok && is_auto_attackable(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        } else {
            helpers::send_action_failed(world, client_id);
        }
        return false;
    }
    if matches!(t.type_name.as_str(), "ControlTower" | "FlameTower") {
        if let Some((p, n)) = positions_of(world, object_id, npc_object_id)
            && (p.z - n.z).abs() < 100
            && is_auto_attackable(world, object_id, npc_object_id)
            && crate::game_loop::space::position::can_see_object(
                world,
                object_id,
                &p,
                npc_object_id,
                &n,
            )
        {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        helpers::send_action_failed(world, client_id);
        return false;
    }
    if t.type_name == "Artefact" {
        if !can_interact(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        }
        return false;
    }
    if model::npc::is_defender_type(&t.type_name) {
        let z_ok = positions_of(world, object_id, npc_object_id)
            .is_some_and(|(a, b)| (a.z - b.z).abs() < 600);
        let attackable = is_auto_attackable(world, object_id, npc_object_id);
        if attackable && z_ok && !helpers::is_alike_dead(world, npc_object_id) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        if !attackable && !can_interact(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        }
        helpers::send_action_failed(world, client_id);
        return false;
    }
    let npc_id = t.id;
    let guard_hates_clicker = t.is_guard()
        && (world
            .objects
            .get_component::<npc::AggroList>(&npc_object_id)
            .is_some_and(|a| a.0.contains_key(&object_id))
            || (crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
                && crate::game_loop::combat::has_attack_stance(world, npc_object_id)));
    if is_auto_attackable(world, object_id, npc_object_id) {
        if !helpers::is_alike_dead(world, npc_object_id) {
            crate::game_loop::combat::start_attack_intent(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        return false;
    }
    if guard_hates_clicker {
        crate::game_loop::combat::attack_intent(world, client_id, object_id, npc_object_id, true);
        return false;
    }
    if !can_interact(world, object_id, npc_object_id) {
        crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        return false;
    }
    if npc_id != 34200
        && !crate::game_loop::character::sit_stand::is_sitting(world, object_id)
        && let Some((p, n)) = positions_of(world, object_id, npc_object_id)
    {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::move_to_pawn(
                object_id,
                npc_object_id,
                100,
                p.x,
                p.y,
                p.z,
                n.x,
                n.y,
                n.z,
            ),
        );
        crate::game_loop::npc::ai::animate_on_talk(world, npc_object_id);
    }
    if crate::game_loop::space::position::is_moving(world, object_id) {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
    }
    if crate::game_loop::space::position::is_moving(world, npc_object_id) {
        world
            .objects
            .remove_component::<components::space::PathWait>(&object_id);
        crate::game_loop::space::position::stop_move_at(world, object_id, None);
    }
    if world.quests.has_start_npc(npc_id) {
        world
            .objects
            .add_components(&object_id, components::player::LastQuestNpc(npc_object_id));
    }
    // Checked before `show_chat_window`, so it also fires for a non-talkable
    // NPC.
    let shown = !crate::game_loop::quests::notify_first_talk(
        world,
        client_id,
        object_id,
        npc_object_id,
        npc_id,
    ) && show_chat_window(world, client_id, npc_object_id, 0);
    if world.cfg.character.player_movement_block_time_ms > 0 {
        crate::game_loop::space::position::requests::update_not_move_until(world, object_id);
    }
    if crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
        && let Some((from, to)) = positions_of(world, object_id, npc_object_id)
        && crate::game_loop::space::position::can_see_object(
            world,
            object_id,
            &from,
            npc_object_id,
            &to,
        )
    {
        crate::game_loop::combat::start_follow_intent(world, object_id, npc_object_id);
    }
    shown
}

/// Returns whether it ended by sending `ActionFailed`.
pub(crate) fn show_chat_window(
    world: &mut World,
    client_id: u32,
    npc_object_id: i32,
    value: i32,
) -> bool {
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_object_id) else {
        return false;
    };
    let Some(t) = npc.template(&world.data) else {
        return false;
    };
    let talkable = world
        .objects
        .get_component::<npc::Talkable>(&npc_object_id)
        .map_or(t.talkable, |own| own.0);
    if !talkable {
        helpers::send_action_failed(world, client_id);
        return true;
    }
    if crate::game_loop::fort::console::show_window(world, client_id, npc_object_id, value) {
        return false;
    }
    let viewer_oid = match world.clients.get(&client_id) {
        Some(crate::game_loop::session::ClientSession::InGame(s)) => s.player_object_id(),
        _ => 0,
    };
    let reputation = world
        .objects
        .get_component::<model::Player>(&viewer_oid)
        .map_or(0, |p| p.reputation);
    if reputation < 0 {
        let cfg = &world.cfg.character;
        let denied_dir = match t.type_name.as_str() {
            "Merchant" if !cfg.alt_karma_player_can_shop => Some("merchant"),
            "Teleporter" if !cfg.alt_karma_player_can_use_gk => Some("teleporter"),
            "Warehouse" if !cfg.alt_karma_player_can_use_warehouse => Some("warehouse"),
            "Fisherman" if !cfg.alt_karma_player_can_shop => Some("fisherman"),
            _ => None,
        };
        if let Some(dir) = denied_dir
            && let Some(html) = crate::game_loop::helpers::read_htm_for_client(
                world,
                client_id,
                format!("{}data/html/{dir}/{}-pk.htm", world.data.root, t.id),
            )
        {
            let html = html.replace("%objectId%", &npc_object_id.to_string());
            helpers::send_to_client(
                world,
                client_id,
                server_packets::npc_html_message(npc_object_id, &html),
            );
            helpers::send_action_failed(world, client_id);
            return true;
        }
    }
    if (t.type_name == "Auctioneer" && value == 0)
        || matches!(t.id, 31093..=31094 | 31172..=31201 | 31239..=31254)
    {
        return false;
    }
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(file) = teleporter::castle_landing_page(world, npc_object_id, viewer_oid)
    {
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &file);
        return false;
    }
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(page) = teleporter::quest_recommendation_page(world, t.id, viewer_oid)
    {
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &format!("{page}.htm"));
        helpers::send_action_failed(world, client_id);
        return true;
    }
    if t.type_name == "BroadcastingTower" {
        let page =
            crate::game_loop::space::observation::tower_page(world, npc_object_id, t.id, value);
        let html = crate::game_loop::helpers::read_htm_for_client(
            world,
            client_id,
            format!("{}data/html/{page}", world.data.root),
        )
        .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string())
        .replace("%objectId%", &npc_object_id.to_string());
        helpers::send_to_client(
            world,
            client_id,
            server_packets::npc_html_message(npc_object_id, &html),
        );
        return false;
    }
    let html = load_chat_window_html(world, client_id, &t.type_name, t.id, value)
        .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string())
        .replace("%objectId%", &npc_object_id.to_string())
        .replace("%npcname%", &t.name);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
    helpers::send_action_failed(world, client_id);
    true
}

fn load_chat_window_html(
    world: &World,
    client_id: u32,
    type_name: &str,
    npc_id: i32,
    value: i32,
) -> Option<String> {
    let root = &world.data.root;
    let pom = if value == 0 {
        npc_id.to_string()
    } else {
        format!("{npc_id}-{value}")
    };
    let read = |p: String| crate::game_loop::helpers::read_htm_for_client(world, client_id, p);
    match type_name {
        "KrateisCubeManager" | "KrateisMatchManager" => {
            let page = crate::game_loop::events::krateis_cube::page(npc_id, value);
            return read(format!("{root}data/html/{page}"));
        }
        "UCManager" | "UCHelper" => {
            return read(format!("{root}data/html/undergroundColiseum/{pom}.htm"));
        }
        _ => {}
    }
    let dir = match type_name {
        "Merchant" => Some("merchant"),
        "Fisherman" => Some("fisherman"),
        "Teleporter" => Some("teleporter"),
        "Warehouse" => Some("warehouse"),
        "Guard" => Some("guard"),
        "PetManager" => Some("petmanager"),
        "VillageMaster" => Some("villagemaster"),
        _ => None,
    };
    match dir {
        Some(dir) => read(format!("{root}data/html/{dir}/{pom}.htm")),
        None => read(format!("{root}data/html/default/{pom}.htm"))
            .or_else(|| read(format!("{root}data/html/npcdefault.htm"))),
    }
}
