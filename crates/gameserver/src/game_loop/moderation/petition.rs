//! Petitions live in memory only; just the post-consultation feedback persists.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::helpers::{is_gm, player_and_fields, player_fields_and_rest};
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::ChatType;
use data::model::Player;
use data::model::petition::{PetitionState, PetitionType};
use db::DbCommand;
use network::server_packets::{self as sp, SmParam, sm_ids};
use std::fmt::Write as _;

use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{client_for_player, send_sm_to_player as send_sm};

const MAX_CONTENT_LEN: usize = 255;

fn is_online(world: &World, object_id: i32) -> bool {
    client_for_player(world, object_id).is_some()
}

pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    if !world.cfg.character.petitioning_allowed {
        return;
    }
    let Some(petition) = world
        .petitions
        .pending
        .values()
        .filter(|p| p.petitioner == object_id)
        .min_by_key(|p| p.id)
    else {
        return;
    };
    for line in &petition.log {
        send_to_player(world, object_id, line.clone());
    }
}

/// GMs hidden from the GM list do not count.
fn any_gm_online(world: &World) -> bool {
    world.clients.values().any(|cs| match cs {
        ClientSession::InGame(s) => {
            let oid = s.player_object_id();
            is_gm(world, oid)
                && world
                    .objects
                    .get_component::<Player>(&oid)
                    .is_some_and(|p| !p.gm_hidden)
        }
        _ => false,
    })
}

/// Goes to every online GM, hidden or not.
fn broadcast_to_gms(world: &World, speaker: i32, author: &str, text: &str) {
    let say = sp::creature_say(speaker, ChatType::HeroVoice, author, text, None);
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs
            && is_gm(world, s.player_object_id())
        {
            cs.send(say.clone());
        }
    }
}

pub(crate) fn on_request_petition(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((sender, (content, type_id))) =
        player_and_fields::<(String, i32)>(world, client_id, body)
    else {
        return;
    };
    let Some(ptype) = PetitionType::from_wire(type_id) else {
        return;
    };

    if !any_gm_online(world) {
        send_sm(
            world,
            sender,
            sm_ids::THERE_ARE_NO_GMS_CURRENTLY_VISIBLE_IN_THE_PUBLIC_LIST_AS_THEY_MAY_BE_PERFORMING_OTHER_FUNCTIONS_AT_THE_MOMENT,
            &[],
        );
        return;
    }
    if !world.cfg.character.petitioning_allowed {
        send_sm(
            world,
            sender,
            sm_ids::THE_GAME_CLIENT_ENCOUNTERED_AN_ERROR_AND_WAS_UNABLE_TO_CONNECT_TO_THE_PETITION_SERVER,
            &[],
        );
        return;
    }
    if world.petitions.is_player_petition_pending(sender) {
        send_sm(
            world,
            sender,
            sm_ids::YOU_MAY_ONLY_SUBMIT_ONE_PETITION_ACTIVE_AT_A_TIME,
            &[],
        );
        return;
    }
    // A negative limit is never reached.
    let limit = usize::try_from(world.cfg.character.max_petitions_pending);
    if limit.is_ok_and(|limit| world.petitions.pending_count() >= limit) {
        send_sm(
            world,
            sender,
            sm_ids::THE_PETITION_SERVICE_IS_CURRENTLY_UNAVAILABLE_PLEASE_SEND_A_SUPPORT_TICKET_BY_VISITING_HTTPS_SUPPORT_4GAME_COM,
            &[],
        );
        return;
    }
    let total = world.petitions.player_total_petition_count(sender).to_i32() + 1;
    if total > world.cfg.character.max_petitions_per_player {
        send_sm(
            world,
            sender,
            sm_ids::WE_HAVE_RECEIVED_S1_PETITIONS_FROM_YOU_TODAY_AND_THAT_IS_THE_MAXIMUM_THAT_YOU_CAN_SUBMIT_IN_ONE_DAY_YOU_CANNOT_SUBMIT_ANY_MORE_PETITIONS,
            &[SmParam::Int(total)],
        );
        return;
    }
    if content.encode_utf16().count() > MAX_CONTENT_LEN {
        send_sm(
            world,
            sender,
            sm_ids::THE_PETITION_CAN_CONTAIN_UP_TO_800_CHARACTERS,
            &[],
        );
        return;
    }

    let name = player_name_or_empty(world, sender);
    let pooled = world.alloc_object_id();
    let id = world
        .petitions
        .submit(pooled, sender, name.clone(), content, ptype);
    broadcast_to_gms(
        world,
        sender,
        "Petition System",
        &format!("{name} has submitted a new petition."),
    );
    send_sm(
        world,
        sender,
        sm_ids::YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_NRECEIPT_NO_IS_S1,
        &[SmParam::Int(id)],
    );
    send_sm(
        world,
        sender,
        sm_ids::YOU_HAVE_SUBMITTED_S1_PETITION_S_NYOU_MAY_SUBMIT_S2_MORE_PETITION_S_TODAY,
        &[
            SmParam::Int(total),
            SmParam::Int(world.cfg.character.max_petitions_per_player - total),
        ],
    );
    send_sm(
        world,
        sender,
        sm_ids::THERE_ARE_S1_PETITIONS_CURRENTLY_ON_THE_WAITING_LIST,
        &[SmParam::Int(world.petitions.pending_count().to_i32())],
    );
}

pub(crate) fn on_request_petition_cancel(world: &mut World, client_id: u32) {
    let Some(sender) = world.player_oid(client_id) else {
        return;
    };

    if world.petitions.is_player_in_consultation(sender) {
        if is_gm(world, sender) {
            if let Some(id) = world.petitions.active_id_of(sender) {
                end_consultation(world, id, PetitionState::Completed);
            }
        } else {
            send_sm(world, sender, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
        }
    } else if world.petitions.is_player_petition_pending(sender) {
        if cancel_pending(world, sender) {
            let remaining = world.cfg.character.max_petitions_per_player
                - world.petitions.player_total_petition_count(sender).to_i32();
            send_sm(
                world,
                sender,
                sm_ids::THE_PETITION_WAS_CANCELED_YOU_MAY_SUBMIT_S1_MORE_PETITION_S_TODAY,
                &[SmParam::Text(remaining.to_string())],
            );
            let name = player_name_or_empty(world, sender);
            broadcast_to_gms(
                world,
                sender,
                "Petition System",
                &format!("{name} has canceled a pending petition."),
            );
        } else {
            send_sm(
                world,
                sender,
                sm_ids::FAILED_TO_CANCEL_PETITION_PLEASE_TRY_AGAIN_LATER,
                &[],
            );
        }
    } else {
        send_sm(
            world,
            sender,
            sm_ids::YOU_HAVE_NOT_SUBMITTED_A_PETITION,
            &[],
        );
    }
}

pub(crate) fn on_request_petition_feedback(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((sender, (_unknown, rate), mut r)) =
        player_fields_and_rest::<(i32, i32)>(world, client_id, body)
    else {
        return;
    };
    let message = r.read_string().unwrap_or_default();
    if !(0..=4).contains(&rate) {
        return;
    }
    let Some((char_name, gm_name)) = world
        .objects
        .get_component::<Player>(&sender)
        .and_then(|p| {
            p.last_petition_gm_name
                .clone()
                .map(|gm| (p.name.clone(), gm))
        })
    else {
        return;
    };
    let _ = world.db.send(DbCommand::StorePetitionFeedback {
        char_name,
        gm_name,
        rate,
        message,
        date: commons::util::now_millis(),
    });
}

pub(crate) fn send_active_petition_message(world: &mut World, speaker: i32, text: &str) -> bool {
    let name = player_name_or_empty(world, speaker);
    let Some((id, as_petitioner)) = world.petitions.participation_of(speaker) else {
        return false;
    };
    let chat_type = if as_petitioner {
        ChatType::PetitionPlayer
    } else {
        ChatType::PetitionGm
    };
    let cs = sp::creature_say(speaker, chat_type, &name, text, None);
    let (petitioner, responder) = {
        let p = world.petitions.pending.get_mut(&id).expect("found above");
        p.log.push(cs.clone());
        (p.petitioner, p.responder)
    };
    let line = crate::game_loop::social::chat::snoop::ChatLine {
        packet: &cs,
        chat_type,
        name: &name,
        text,
    };
    // Check the responder first: if they are gone the consultation ends instead
    // of receiving the line.
    match responder {
        Some(r) if is_online(world, r) => line.send_to(world, r),
        Some(_) => end_consultation(world, id, PetitionState::ResponderMissing),
        None => {}
    }
    line.send_to(world, petitioner);
    true
}

pub(crate) fn accept_petition(world: &mut World, gm: i32, id: i32) {
    if world.petitions.is_player_in_consultation(gm) {
        send_sm(
            world,
            gm,
            sm_ids::YOU_MAY_ONLY_SUBMIT_ONE_PETITION_ACTIVE_AT_A_TIME,
            &[],
        );
        return;
    }
    let state = world
        .petitions
        .pending
        .get(&id)
        .map(|p| (p.state == PetitionState::InProcess, p.responder.is_some()));
    match state {
        Some((true, _)) => {
            send_sm(world, gm, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
            return;
        }
        None | Some((false, true)) => {
            send_sm(world, gm, sm_ids::NOT_UNDER_PETITION_CONSULTATION, &[]);
            return;
        }
        Some((false, false)) => {}
    }

    let gm_name = player_name_or_empty(world, gm);
    let petitioner = {
        let p = world.petitions.pending.get_mut(&id).expect("checked above");
        p.responder = Some(gm);
        p.responder_name = Some(gm_name.clone());
        p.state = PetitionState::InProcess;
        p.petitioner
    };
    send_sm(
        world,
        petitioner,
        sm_ids::PETITION_APPLICATION_ACCEPTED,
        &[],
    );
    send_sm(
        world,
        gm,
        sm_ids::YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_NRECEIPT_NO_IS_S1,
        &[SmParam::Int(id)],
    );
    let petitioner_name = player_name_or_empty(world, petitioner);
    send_sm(
        world,
        gm,
        sm_ids::STARTING_PETITION_CONSULTATION_WITH_C1,
        &[SmParam::Text(petitioner_name)],
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&petitioner) {
        p.last_petition_gm_name = Some(gm_name);
    }
}

pub(crate) fn reject_petition(world: &mut World, gm: i32, id: i32) {
    let ok = world
        .petitions
        .pending
        .get(&id)
        .is_some_and(|p| p.responder.is_none());
    if ok {
        let gm_name = player_name_or_empty(world, gm);
        if let Some(p) = world.petitions.pending.get_mut(&id) {
            p.responder = Some(gm);
            p.responder_name = Some(gm_name);
        }
        end_consultation(world, id, PetitionState::ResponderReject);
    } else {
        send_sm(
            world,
            gm,
            sm_ids::FAILED_TO_CANCEL_PETITION_PLEASE_TRY_AGAIN_LATER,
            &[],
        );
    }
    send_pending_list(world, gm);
}

pub(crate) fn reset_petitions(world: &mut World, gm: i32) {
    if world.petitions.any_in_process() {
        send_sm(world, gm, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
        return;
    }
    world.petitions.pending.clear();
    send_pending_list(world, gm);
}

fn format_submit_time(millis: i64) -> String {
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// The player's text must be escaped (`html_text`) and substituted last, or it
/// could inject buttons.
pub(crate) fn view_petition(world: &World, gm: i32, id: i32) {
    if !is_gm(world, gm) {
        return;
    }
    let Some(p) = world.petitions.pending.get(&id) else {
        return;
    };
    let Some(page) = crate::game_loop::helpers::read_htm_for(
        world,
        gm,
        format!("{}data/html/admin/petition.htm", world.data.root),
    ) else {
        return;
    };
    let html = page
        .replace("%petition%", &id.to_string())
        .replace("%time%", &format_submit_time(p.submit_time))
        .replace("%type%", &p.ptype.as_label())
        .replace("%petitioner%", &p.petitioner_name)
        .replace("%online%", online_color(world, p.petitioner))
        .replace("%text%", &crate::game_loop::helpers::html_text(&p.content));
    send_to_player(world, gm, sp::npc_html_message(0, &html));
}

fn online_color(world: &World, object_id: i32) -> &'static str {
    if is_online(world, object_id) {
        "00FF00"
    } else {
        "999999"
    }
}

const BUTTON: &str = "back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"";

pub(crate) fn send_pending_list(world: &World, gm: i32) {
    let mut body = format!(
        "<html><body><center><table width=270><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 {BUTTON}></td><td width=180><center>Petition Menu</center></td><td width=45><button value=\"Back\" action=\"bypass admin_admin7\" width=45 height=21 {BUTTON}></td></tr></table><br><table width=\"270\"><tr><td><table width=\"270\"><tr><td><button value=\"Reset\" action=\"bypass -h admin_reset_petitions\" width=\"80\" height=\"21\" {BUTTON}></td><td align=right><button value=\"Refresh\" action=\"bypass -h admin_view_petitions\" width=\"80\" height=\"21\" {BUTTON}></td></tr></table><br></td></tr>"
    );
    if world.petitions.pending.is_empty() {
        body.push_str("<tr><td>There are no currently pending petitions.</td></tr>");
    } else {
        body.push_str("<tr><td><font color=\"LEVEL\">Current Petitions:</font><br></td></tr>");
    }
    let mut ids: Vec<i32> = world.petitions.pending.keys().copied().collect();
    ids.sort_unstable();
    let mut color = true;
    for (count, id) in ids.into_iter().enumerate() {
        let p = &world.petitions.pending[&id];
        let _ = write!(
            body,
            "<tr><td width=\"270\"><table width=\"270\" cellpadding=\"2\" bgcolor={}><tr><td width=\"130\">{}</td><td width=\"140\" align=right><font color=\"{}\">{}</font></td></tr><tr><td width=\"130\">",
            if color { "131210" } else { "444444" },
            format_submit_time(p.submit_time),
            online_color(world, p.petitioner),
            p.petitioner_name
        );
        if p.state == PetitionState::InProcess {
            let responder = p.responder.unwrap_or(0);
            let _ = write!(
                body,
                "<font color=\"{}\">{}</font>",
                online_color(world, responder),
                p.responder_name.as_deref().unwrap_or("")
            );
        } else {
            let _ = write!(
                body,
                "<table width=\"130\" cellpadding=\"2\"><tr><td><button value=\"View\" action=\"bypass -h admin_view_petition {id}\" width=\"50\" height=\"21\" {BUTTON}></td><td><button value=\"Reject\" action=\"bypass -h admin_reject_petition {id}\" width=\"50\" height=\"21\" {BUTTON}></td></tr></table>"
            );
        }
        let _ = write!(
            body,
            "</td><td width=\"140\" align=right>{}</td></tr></table></td></tr>",
            p.ptype.as_label()
        );
        color = !color;
        if count + 1 > 10 {
            body.push_str(
                "<tr><td><font color=\"LEVEL\">There is more pending petition...</font><br></td></tr>",
            );
            break;
        }
    }
    body.push_str("</table></center></body></html>");
    send_to_player(world, gm, sp::npc_html_message(0, &body));
}

fn cancel_pending(world: &mut World, player: i32) -> bool {
    let Some((id, as_petitioner)) = world.petitions.participation_of(player) else {
        return false;
    };
    let end_state = if as_petitioner {
        PetitionState::PetitionerCancel
    } else {
        PetitionState::ResponderCancel
    };
    end_consultation(world, id, end_state);
    true
}

fn end_consultation(world: &mut World, id: i32, end_state: PetitionState) {
    let Some(mut petition) = world.petitions.take_pending(id) else {
        return;
    };
    petition.state = end_state;
    let petitioner = petition.petitioner;
    let petitioner_name = petition.petitioner_name.clone();
    let responder = petition.responder;

    if let Some(r) = responder
        && is_online(world, r)
    {
        if end_state == PetitionState::ResponderReject {
            send_sm(
                world,
                petitioner,
                sm_ids::S1_2,
                &[SmParam::Text(
                    "Your petition was rejected. Please try again later.".to_string(),
                )],
            );
        } else {
            send_sm(
                world,
                r,
                sm_ids::PETITION_CONSULTATION_WITH_C1_HAS_ENDED,
                &[SmParam::Text(petitioner_name)],
            );
            if end_state == PetitionState::PetitionerCancel {
                send_sm(
                    world,
                    r,
                    sm_ids::RECEIPT_NO_S1_PETITION_CANCELLED,
                    &[SmParam::Int(id)],
                );
            }
        }
    }

    if is_online(world, petitioner) {
        send_sm(
            world,
            petitioner,
            sm_ids::THIS_ENDS_THE_GM_PETITION_CONSULTATION_NPLEASE_GIVE_US_FEEDBACK_ON_THE_PETITION_SERVICE,
            &[],
        );
        send_to_player(world, petitioner, sp::petition_vote());
    }

    world.petitions.completed.insert(id, petition);
}

pub(crate) fn force_petition(world: &mut World, gm: i32, target: i32, text: &str) {
    // No pending-petition check: a player may hold several forced petitions at
    // once.
    let Some(ptype) = PetitionType::from_wire(9) else {
        return;
    };
    let name = player_name_or_empty(world, target);
    let pooled = world.alloc_object_id();
    let id = world
        .petitions
        .submit(pooled, target, name.clone(), text.to_string(), ptype);
    broadcast_to_gms(
        world,
        target,
        "Petition System",
        &format!("{name} has submitted a new petition."),
    );
    accept_petition(world, gm, id);
}
