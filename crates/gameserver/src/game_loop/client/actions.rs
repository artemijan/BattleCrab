//! `RequestActionUse` (0x45) and the `handlers/playeractions/*` family — every
//! non-skill button on the action bar, and the `/command` aliases that share
//! them (`/sit`, `/run`, `/socialbow`, the pet and servitor orders).
//!
//! **This module exists because the dispatch used to be an allow-list.** The
//! handler lived in `servitor/ai.rs` and matched seven hard-coded ids plus the
//! `ServitorSkillUse` table; every other id returned with no packet, no message
//! and no log line. That silently dropped the 20 `SocialAction` rows (all
//! emotes), `RunWalk`, and the whole pet command set — 66 of the 251 rows this
//! dist declares. None of it ever became a `TODO` marker, because nothing in
//! the code knew the rows existed.
//!
//! So the dispatch is now what Java's is: a **table**. `ActionData.xml` maps
//! `id → handler(option)`, this module maps handler name → behaviour, and a
//! name with no arm here says so in the log
//! (Java: `"Couldn't find handler with name: …"`). Adding a handler is one
//! match arm; forgetting one is visible.
//!
//! The handler bodies live next to the system they drive — the servitor orders
//! in `servitor/ai.rs`, the seated toggle in `sit_stand.rs`, the store windows
//! in `private_store.rs`/`crafting.rs` — and this module is the router, exactly
//! as `PlayerActionHandler` is in Java.

use crate::game_loop::helpers::{
    is_alike_dead, is_dead, is_fake_death, send_action_failed, send_sm_bare_to_client,
};
use data::model::Player;
use data::model::components;

use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use network::client_packets::combat::RequestActionUse;
use network::server_packets::{self, sm_ids};
use tracing::warn;

pub mod action {
    pub const SIT_STAND: i32 = 0;
    #[allow(dead_code)]
    pub const SERVITOR_STOP: i32 = 23;
    /// `ActionData.xml` has no row for this action; it is handled outside the
    /// handler table.
    pub const GENERAL_MANUFACTURE: i32 = 51;
}

pub(crate) fn handle_request_action_use(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = RequestActionUse::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    if (is_fake_death(world, object_id) && pkt.action_id != action::SIT_STAND)
        || is_dead(world, object_id)
        || crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
    {
        send_action_failed(world, client_id);
        return;
    }

    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, pkt.action_id)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
        );
        send_action_failed(world, client_id);
        return;
    }

    // An empty action list refuses every action, not none.
    if !transform_allows(world, object_id, pkt.action_id) {
        send_action_failed(world, client_id);
        warn!(
            "player_actions: {object_id} used action {} which the transform does not grant",
            pkt.action_id
        );
        return;
    }

    let Some(row) = world.data.action_data.row(pkt.action_id).cloned() else {
        if pkt.action_id == action::GENERAL_MANUFACTURE {
            general_manufacture(world, client_id);
        } else {
            super::dispatch::report_probe(
                world,
                client_id,
                super::probes::Probe::Bypass(&format!("RequestActionUse {}", pkt.action_id)),
            );
        }
        return;
    };

    dispatch(world, client_id, object_id, &row, pkt);
}

fn dispatch(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    row: &data::action_data::ActionRow,
    pkt: RequestActionUse,
) {
    match row.handler.as_str() {
        // The client carries these out by itself: nothing to do.
        "None" | "TeleportBookmark" => {}
        "SitStand" => crate::game_loop::character::sit_stand::handle_sit_stand(world, object_id),
        "RunWalk" => run_walk(world, object_id),
        "SocialAction" => social_action(world, client_id, object_id, row.option),
        "AirshipAction" => {
            crate::game_loop::space::clan_airships::airship_action(world, object_id, row.option);
        }
        "BotReport" => crate::game_loop::moderation::bot_report::handle_bot_report_action(
            world, client_id, object_id,
        ),
        "TacticalSignUse" => crate::game_loop::party::handle_tactical_sign_use(
            world, client_id, object_id, row.option,
        ),
        "TacticalSignTarget" => crate::game_loop::party::handle_tactical_sign_target(
            world, client_id, object_id, row.option,
        ),
        "InstanceZoneInfo" => {
            super::user_commands::send_inzone_waiting(world, client_id, object_id, false);
        }
        "PrivateStore" => private_store(world, client_id, row.option),
        "Ride" => ride(world, client_id, object_id),
        "ServitorHold" | "ServitorAttack" | "ServitorStop" | "ServitorSkillUse"
        | "ServitorMove" | "ServitorMode" | "UnsummonServitor" => {
            crate::game_loop::servitor::handle_servitor_action(
                world,
                client_id,
                object_id,
                &row.handler,
                row.option,
                pkt.ctrl_pressed,
                pkt.shift_pressed,
            );
        }
        "PetHold" | "PetAttack" | "PetStop" | "PetMove" | "UnsummonPet" | "PetSkillUse" => {
            crate::game_loop::servitor::handle_pet_action(
                world,
                client_id,
                object_id,
                &row.handler,
                row.option,
                pkt.ctrl_pressed,
                pkt.shift_pressed,
            );
        }
        other => {
            warn!(
                "player_actions: couldn't find handler with name: {other} (action {}, option {}, ctrl={}, shift={})",
                pkt.action_id, row.option, pkt.ctrl_pressed, pkt.shift_pressed
            );
        }
    }
}

fn transform_allows(world: &World, object_id: i32, action_id: i32) -> bool {
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return true;
    };
    if player.transform_id == 0 {
        return true;
    }
    let is_female = player.is_female;
    let Some(tf) = world.data.transforms.get(player.transform_id) else {
        return true;
    };
    tf.template(is_female).actions.contains(&action_id)
}

pub(crate) fn run_walk(world: &mut World, object_id: i32) {
    let running = world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .is_some_and(|s| s.running);
    set_running(world, object_id, !running);
}

pub(crate) fn set_running(world: &mut World, object_id: i32, running: bool) {
    let Some(speeds) = world
        .objects
        .get_component_mut::<components::stats::Speeds>(&object_id)
    else {
        return;
    };
    if speeds.running == running {
        return;
    }
    speeds.running = running;
    let run_spd = speeds.run_spd;
    if run_spd != 0.0 {
        let pkt = server_packets::change_move_type(object_id, running);
        broadcast::broadcast_including_self(world, object_id, &pkt);
    }
    if world.objects.has_component::<Player>(&object_id) {
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }
}

fn social_action(world: &mut World, client_id: u32, object_id: i32, option: i32) {
    match option {
        2..=15 | 28 | 29 => {
            use_social(world, client_id, object_id, option);
        }
        30 => {
            if use_social(world, client_id, object_id, option) {
                crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
            }
        }
        16..=18 => crate::game_loop::social::couple_action::use_couple_social(
            world, client_id, object_id, option,
        ),
        other => {
            warn!("player_actions: SocialAction with unknown option {other}");
        }
    }
}

/// Returns `false` only for a fisher: a refused social still answers `true`, so
/// Show Off refreshes the character anyway.
fn use_social(world: &mut World, client_id: u32, object_id: i32, social_id: i32) -> bool {
    if world
        .objects
        .get_component::<components::player::FishingSession>(&object_id)
        .is_some_and(|f| f.is_fishing)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_DO_THAT_WHILE_FISHING_3);
        return false;
    }
    if can_make_social_action(world, object_id) {
        let pkt = server_packets::social_action(object_id, social_id);
        broadcast::broadcast_including_self(world, object_id, &pkt);
        crate::game_loop::quests::notify_social_action(world, object_id, social_id);
    }
    true
}

fn can_make_social_action(world: &mut World, object_id: i32) -> bool {
    let store_none = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.store_type == 0);
    store_none
        && crate::game_loop::character::requests::active_requester(world, object_id).is_none()
        && !is_alike_dead(world, object_id)
        && !crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        && !world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
        && !world
            .objects
            .has_component::<components::combat::Intent>(&object_id)
        && !world
            .objects
            .has_component::<components::space::Movement>(&object_id)
        && !crate::game_loop::character::sit_stand::is_resting(world, object_id)
}

fn private_store(world: &mut World, client_id: u32, option: i32) {
    crate::game_loop::commerce::private_store::handle_store_action(world, client_id, option);
}

fn general_manufacture(world: &mut World, client_id: u32) {
    crate::game_loop::commerce::crafting::open_general_manufacture(world, client_id);
}

fn ride(world: &mut World, client_id: u32, object_id: i32) {
    super::user_commands::mount(world, client_id, object_id);
}
