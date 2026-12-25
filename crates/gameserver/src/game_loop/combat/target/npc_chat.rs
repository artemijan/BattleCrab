//! The `NpcAction` interact path (G8): talking to a targeted NPC and opening
//! its chat window.

use super::attackable::{can_interact, is_auto_attackable};
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::npc::teleporter;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model;
use data::model::{components, npc};
use network::server_packets;

/// The `NpcAction` interact branch (second click on the current NPC target):
/// monsters start the auto-attack loop (G9); everything else in interaction
/// range opens its chat window (`Npc.showChatWindow`). Out of range, the
/// player walks in first (`combat::start_interact_intent`, Java's
/// `AI_INTENTION_INTERACT`) and this function is re-entered on arrival —
/// matching Java's `Player.doInteract` re-dispatching `onAction`.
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
    // `PetClick`/`SummonClick`: the owner interacting with their **own**
    // summon never reaches the NPC talk/attack flow — Java shows the status
    // window (`PetStatusShow`) and fires `ON_PLAYER_SUMMON_TALK`, whose only
    // listener on this dist is the Sin Eater's grumbling.
    if crate::game_loop::servitor::owner_of(world, npc_object_id) == Some(object_id) {
        let is_pet = world
            .objects
            .has_component::<components::summons::PetOf>(&npc_object_id);
        // `PetClick`: beyond 150 the owner walks up first
        // (`Intention.INTERACT`), which re-enters here on arrival.
        // `SummonClick` has no range check.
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
        // Only `SummonClick` follows it with an `ActionFailed`.
        if !is_pet {
            helpers::send_action_failed(world, client_id);
        }
        (world.script_hooks.on_summon_talk)(world, npc_object_id);
        return false;
    }
    // `PetClick`/`SummonClick` on **someone else's** summon: a summon is no
    // `Npc` in Java, so it never talks. It is attacked when its owner may be
    // (`Summon.isAutoAttackable`); otherwise a pet beyond 150 is walked up
    // to and a near one does nothing, and a servitor gets an `ActionFailed`
    // and is followed (`setIntention(FOLLOW, target)`).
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
            if !crate::game_loop::space::distance::within_2d(world, object_id, npc_object_id, 150.0)
            {
                crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
            } else {
                crate::game_loop::space::position::requests::update_not_move_until(
                    world, object_id,
                );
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
    // `Player.doInteract` on a player (the arrival of the walk a click on a
    // store owner starts): an `ActionFailed`, then the window of whichever
    // store they keep — `PrivateStoreListSell` for SELL and PACKAGE_SELL,
    // `PrivateStoreListBuy` for BUY, `RecipeShopSellList` for MANUFACTURE.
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
            // A buy store reads the other way round: the clicker is the seller.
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
    // `Block.onAction`: a block is only ever selected; the second click does
    // nothing.
    if t.type_name == "Block" {
        helpers::send_action_failed(world, client_id);
        return false;
    }
    // `TamedBeast.onAction` / `SiegeFlag.onAction`: the second click attacks
    // when the beast (the flag) is auto-attackable and within 100 in height,
    // otherwise it is an `ActionFailed` — neither ever talks.
    if matches!(t.type_name.as_str(), "TamedBeast" | "SiegeFlag") {
        let z_ok = matches!(
            (
                maybe_position(world, object_id),
                maybe_position(world, npc_object_id),
            ),
            (Some(a), Some(b)) if (a.z - b.z).abs() < 100
        );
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
    // `Tower.onAction`: the second click attacks when the tower is open to
    // the player, within 100 in height and in sight; a tower never talks.
    if matches!(t.type_name.as_str(), "ControlTower" | "FlameTower") {
        if let (Some(p), Some(n)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        ) && (p.z - n.z).abs() < 100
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
    // `ArtefactClick`: no attack and no talk — out of reach the player walks
    // up, and that is all.
    if t.type_name == "Artefact" {
        if !can_interact(world, object_id, npc_object_id) {
            crate::game_loop::combat::start_interact_intent(world, object_id, npc_object_id);
        }
        return false;
    }
    // `Defender.onAction` (a fortress commander's too): the second click
    // attacks when the guard is open to the player, standing and within 600 in
    // height; otherwise the player walks up, and that is all — a siege guard
    // never talks. The port attacked at any height and opened a chat window.
    if model::npc::is_defender_type(&t.type_name) {
        let z_ok = matches!(
            (
                maybe_position(world, object_id),
                maybe_position(world, npc_object_id),
            ),
            (Some(a), Some(b)) if (a.z - b.z).abs() < 600
        );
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
    // Everything below hands `world` out mutably, so take what we need off the
    // template first.
    let npc_id = t.id;
    // `Guard.onAction`: a player on the guard's aggro list (one who struck it)
    // is attacked on the second click rather than talked to.
    // A fake player guard fighting anyone is attacked the same way
    // (`isFakePlayer() && isInCombat()`).
    let guard_hates_clicker = t.is_guard()
        && (world
            .objects
            .get_component::<npc::AggroList>(&npc_object_id)
            .is_some_and(|a| a.0.contains_key(&object_id))
            || (crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
                && crate::game_loop::combat::has_attack_stance(world, npc_object_id)));
    // `NpcClick`: `isAutoAttackable(player) && !isAlikeDead()` attacks — a
    // monster, a siege guard to an attacker, a siege tower or flag while its
    // siege runs. An auto-attackable corpse gets nothing at all.
    if is_auto_attackable(world, object_id, npc_object_id) {
        if !helpers::is_alike_dead(world, npc_object_id) {
            // No dontMove for melee: Java's `onAction` path has no shift
            // to carry (case 1 goes to `onActionShift`), and `AttackRequest`
            // reads its shift byte only to discard it.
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
    // `player.sendPacket(new MoveToPawn(player, npc, 100))` turns the player
    // to the NPC, except at the Mystic Tavern globe and while seated.
    if npc_id != 34200
        && !crate::game_loop::character::sit_stand::is_sitting(world, object_id)
        && let (Some(p), Some(n)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        )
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
    // `isMoving()` on both sides, so a path search still out counts. A
    // player still moving inside the interaction distance gets
    // `setIntention(ACTIVE)`, which for a player is IDLE: the follow, the
    // intention and a held-back move go, and the walk stops.
    if crate::game_loop::space::position::is_moving(world, object_id) {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
    }
    // Talking to a moving NPC is `player.stopMove(null)`: unconditional, so a
    // standing player's `StopMove` goes out too, and `_move = null` drops a
    // search still out.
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
    // `NpcAction`: an `ON_NPC_FIRST_TALK` listener replaces the chat window
    // outright. The check sits *before* `showChatWindow` in Java, so it also
    // fires for a non-talkable NPC (where `showChatWindow` would have bailed).
    let shown = !crate::game_loop::quests::notify_first_talk(
        world,
        client_id,
        object_id,
        npc_object_id,
        npc_id,
    ) && show_chat_window(world, client_id, npc_object_id, 0);
    // `if (PLAYER_MOVEMENT_BLOCK_TIME > 0) player.updateNotMoveUntil()`.
    if world.cfg.character.player_movement_block_time_ms > 0 {
        crate::game_loop::space::position::requests::update_not_move_until(world, object_id);
    }
    // `if (npc.isFakePlayer() && GeoEngine.canSeeTarget(player, npc))
    // player.getAI().setIntention(FOLLOW, npc)`: talking to a fake player
    // walks after it.
    if crate::game_loop::npc::fake_player::is_fake(world, npc_object_id)
        && let (Some(from), Some(to)) = (
            maybe_position(world, object_id),
            maybe_position(world, npc_object_id),
        )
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

/// Port of `Npc.showChatWindow(player, value)`: send the NPC dialog page
/// `value` (0 = the NPC's landing page, N = the `<id>-<N>.htm` follow-up that
/// the `Chat N` bypass buttons walk to). Java also gates PK players out of
/// merchant/teleporter/warehouse dialogs via the `-pk.htm` pages
/// (`showPkDenyChatWindow`).
///
/// Returns whether it ended with Java's `ActionFailed`: after the page, after
/// a `-pk.htm` refusal and for a non-talkable NPC — not on the castle
/// gatekeeper and broadcasting tower overrides, nor on the pages Java skips.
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
    // `showChatWindow`'s reputation gate, before anything else it does. Java
    // writes it as an `if / else if` chain over the config-and-type pairs, but
    // an NPC has exactly one type, so a match over the type is the same thing
    // and says so more plainly.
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
        // `showPkDenyChatWindow` returns false when the page is absent, and
        // Java then falls through to the ordinary dialog — so a criminal is
        // refused only at the NPCs the datapack wrote a refusal for.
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
    // Java bails on the landing page of an `Auctioneer`, and on the id ranges
    // that belong to NPCs driven entirely by their own script windows.
    if (t.type_name == "Auctioneer" && value == 0)
        || matches!(t.id, 31093..=31094 | 31172..=31201 | 31239..=31254)
    {
        return false;
    }
    // `Teleporter.showChatWindow`: a gatekeeper standing on castle ground has
    // three landing pages — the owner clan's, the "busy" page while that
    // castle's siege runs, and the "no" page for everyone else.
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(file) = teleporter::castle_landing_page(world, npc_object_id, viewer_oid)
    {
        teleporter::send_teleporter_html(world, client_id, npc_object_id, &file);
        return false;
    }
    // `Teleporter.getHtmlPath`: on the landing page, a gatekeeper of a basic
    // mission the player is on recommends that quest instead.
    if t.type_name == "Teleporter"
        && value == 0
        && let Some(page) = teleporter::quest_recommendation_page(world, t.id, viewer_oid)
    {
        // `getHtmlPath` inside `Npc.showChatWindow`, so the tail follows.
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
    // "Send a Server->Client ActionFailed to the Player in order to avoid
    // that the client wait another packet".
    helpers::send_action_failed(world, client_id);
    true
}

/// `getHtmlPath` across the instance classes this slice can meet: each
/// subclass roots its dialogs in its own `data/html/<dir>/` (no fallback —
/// Java shows the "text is missing" stub); plain `Folk`/`Npc` use
/// `data/html/default/` falling back to `npcdefault.htm`. Page `value` picks
/// `<id>.htm` (0) or `<id>-<value>.htm`. Read through `HtmCache`
/// ([`data::htm_cache`]), so with the eager cache a missing page costs a
/// map lookup, not a disk probe.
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
            let page = crate::game_loop::events::underground_coliseum::page(npc_id, value);
            return read(format!("{root}data/html/{page}"));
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
