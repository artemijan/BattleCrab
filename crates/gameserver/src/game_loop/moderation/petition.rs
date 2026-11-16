//! GM petitions (G31) — port of Java `RequestPetition`/`RequestPetitionCancel`/
//! `RequestPetitionFeedback` + `PetitionManager` + `AdminPetition`. Petitions
//! are in-memory (`World.petitions`); only the post-consultation feedback
//! persists. The `PetitionManager` holds state; the notice/HTML orchestration
//! lives here, where the client sessions are reachable.

use crate::db::DbCommand;
use crate::enums::ChatType;
use crate::game_loop::helpers::is_gm;
use crate::game_loop::helpers::send_to_player;
use crate::model::Player;
use crate::model::petition::{PetitionState, PetitionType};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::session::ClientSession;
use crate::world::World;
use commons::network::PacketReader;

use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::{client_for_player, send_sm_to_player as send_sm};

/// Java `Petition`'s 255-char content cap.
const MAX_CONTENT_LEN: usize = 255;

// --- small send helpers -----------------------------------------------------

fn is_online(world: &World, object_id: i32) -> bool {
    client_for_player(world, object_id).is_some()
}

/// Java `AdminData.isGmOnline` — at least one GM is connected.
fn any_gm_online(world: &World) -> bool {
    world.clients.values().any(|cs| match cs {
        ClientSession::InGame(s) => is_gm(world, s.player_object_id()),
        _ => false,
    })
}

/// Java `AdminData.broadcastToGMs(new CreatureSay(player, HERO_VOICE, author,
/// text))` — a `HeroVoice` line to every online GM, spoken by `speaker`
/// under the name `author`.
fn broadcast_to_gms(world: &World, speaker: i32, author: &str, text: &str) {
    let say = sp::creature_say(
        speaker,
        ChatType::HeroVoice,
        author,
        text,
        None,
        crate::game_loop::social::chat::player_say_tail(world, speaker, ChatType::HeroVoice),
    );
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs
            && is_gm(world, s.player_object_id())
        {
            cs.send(say.clone());
        }
    }
}

// --- client packets ---------------------------------------------------------

/// `RequestPetition` (0x89): a player files a petition (content + type 1-9).
pub(crate) fn on_request_petition(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(sender) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let Some(content) = r.read_string() else {
        return;
    };
    let Some(type_id) = r.read_i32() else {
        return;
    };
    let Some(ptype) = PetitionType::from_wire(type_id) else {
        return; // Java: type <= 0 || type >= 10 → drop
    };

    if !any_gm_online(world) {
        send_sm(
            world,
            sender,
            sm_ids::THERE_ARE_NO_GMS_CURRENTLY_VISIBLE,
            &[],
        );
        return;
    }
    if !world.cfg.character.petitioning_allowed {
        send_sm(
            world,
            sender,
            sm_ids::THE_GAME_CLIENT_ENCOUNTERED_AN_ERROR_PETITION_SERVER,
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
    if world.petitions.pending_count() >= world.cfg.character.max_petitions_pending as usize {
        send_sm(
            world,
            sender,
            sm_ids::THE_PETITION_SERVICE_IS_CURRENTLY_UNAVAILABLE,
            &[],
        );
        return;
    }
    let total = world.petitions.player_total_petition_count(sender) as i32 + 1;
    if total > world.cfg.character.max_petitions_per_player {
        send_sm(
            world,
            sender,
            sm_ids::WE_HAVE_RECEIVED_S1_PETITIONS_FROM_YOU_TODAY_MAXIMUM,
            &[SmParam::Int(total)],
        );
        return;
    }
    if content.chars().count() > MAX_CONTENT_LEN {
        send_sm(
            world,
            sender,
            sm_ids::YOUR_GLOBAL_SUPPORT_REQUEST_CAN_CONTAIN_UP_TO_800_CHARACTERS,
            &[],
        );
        return;
    }

    let id = submit_petition(world, sender, content, ptype);
    send_sm(
        world,
        sender,
        sm_ids::YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_RECEIPT_NO_IS_S1,
        &[SmParam::Int(id)],
    );
    send_sm(
        world,
        sender,
        sm_ids::YOU_HAVE_SUBMITTED_S1_PETITIONS_YOU_MAY_SUBMIT_S2_MORE_TODAY,
        &[
            SmParam::Int(total),
            SmParam::Int(world.cfg.character.max_petitions_per_player - total),
        ],
    );
    send_sm(
        world,
        sender,
        sm_ids::THERE_ARE_S1_PETITIONS_CURRENTLY_ON_THE_WAITING_LIST,
        &[SmParam::Int(world.petitions.pending_count() as i32)],
    );
}

/// `RequestPetitionCancel` (0x8A): a petitioner cancels a pending petition, or a
/// GM ends an active consultation.
pub(crate) fn on_request_petition_cancel(world: &mut World, client_id: u32) {
    let Some(sender) = world.player_oid(client_id) else {
        return;
    };

    if world.petitions.is_player_in_consultation(sender) {
        if is_gm(world, sender) {
            // GM ends the consultation they're handling (COMPLETED).
            if let Some(id) = world.petitions.active_id_of(sender) {
                end_consultation(world, id, PetitionState::Completed);
            }
        } else {
            send_sm(world, sender, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
        }
    } else if world.petitions.is_player_petition_pending(sender) {
        if cancel_pending(world, sender) {
            let remaining = world.cfg.character.max_petitions_per_player
                - world.petitions.player_total_petition_count(sender) as i32;
            send_sm(
                world,
                sender,
                sm_ids::THE_PETITION_WAS_CANCELED_YOU_MAY_SUBMIT_S1_MORE_TODAY,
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
            send_sm(world, sender, sm_ids::FAILED_TO_CANCEL_PETITION, &[]);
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

/// `RequestPetitionFeedback` (0xC9): the petitioner's post-consultation rating —
/// the only petition state that persists (`petition_feedback`).
pub(crate) fn on_request_petition_feedback(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(sender) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let _unknown = r.read_i32();
    let Some(rate) = r.read_i32() else { return };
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
        return; // Java: no lastPetitionGmName → drop
    };
    let _ = world.db.send(DbCommand::StorePetitionFeedback {
        char_name,
        gm_name,
        rate,
        message,
        date: commons::util::now_millis(),
    });
}

// --- petition chat (Say2 PETITION_PLAYER / PETITION_GM) ----------------------

/// Java `PetitionManager.sendActivePetitionMessage`: route a consultation chat
/// line to both participants and append it to the transcript. Returns whether
/// the speaker was a participant in some pending petition.
pub(crate) fn send_active_petition_message(world: &mut World, speaker: i32, text: &str) -> bool {
    let name = player_name_or_empty(world, speaker);
    // Find the petition the speaker participates in and its role.
    let Some((id, as_petitioner)) = world.petitions.participation_of(speaker) else {
        return false;
    };
    let chat_type = if as_petitioner {
        ChatType::PetitionPlayer
    } else {
        ChatType::PetitionGm
    };
    let cs = sp::creature_say(
        speaker,
        chat_type,
        &name,
        text,
        None,
        crate::game_loop::social::chat::player_say_tail(world, speaker, chat_type),
    );
    let (petitioner, responder) = {
        let p = world.petitions.pending.get_mut(&id).expect("found above");
        p.log.push(cs.clone());
        (p.petitioner, p.responder)
    };
    send_to_player(world, petitioner, cs.clone());
    if let Some(r) = responder {
        send_to_player(world, r, cs);
    }
    true
}

// --- GM actions (Java `AdminPetition` + the manager) ------------------------

/// Java `AdminPetition.onCommand`. The petition id is
/// `parseInt(command.split(" ")[1])`, -1 when missing or bad, and every
/// branch but the two `equals` ones runs with it anyway. The branches test
/// `equals` / `startsWith` in Java's order, so `//view_petitions 5` (no
/// longer equal) falls to `startsWith("admin_view_petition")` and views
/// petition 5.
///
/// `//force_peti` takes `command.substring(15)` as the text. `admin_force_peti`
/// is 16 characters long, so the text keeps the command's last `i` and the
/// `StringIndexOutOfBoundsException` behind "Usage: //force_peti text" can't
/// happen. The petition is submitted as type 9 (OTHER) with no check for one
/// the player already has, then accepted for the GM.
pub(crate) fn admin_petition(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let petition_id = full
        .split(' ')
        .nth(1)
        .and_then(|t| t.parse::<i32>().ok())
        .unwrap_or(-1);
    if full == "admin_view_petitions" {
        send_pending_list(world, gm);
    } else if full.starts_with("admin_view_petition") {
        view_petition(world, client_id, gm, petition_id);
    } else if full.starts_with("admin_accept_petition") {
        if world.petitions.is_player_in_consultation(gm) {
            send_sm(
                world,
                gm,
                sm_ids::YOU_MAY_ONLY_SUBMIT_ONE_PETITION_ACTIVE_AT_A_TIME,
                &[],
            );
            return;
        }
        if world
            .petitions
            .pending
            .get(&petition_id)
            .is_some_and(|p| p.state == PetitionState::InProcess)
        {
            send_sm(world, gm, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
            return;
        }
        if !accept_petition(world, gm, petition_id) {
            send_sm(world, gm, sm_ids::NOT_UNDER_PETITION_CONSULTATION, &[]);
        }
    } else if full.starts_with("admin_reject_petition") {
        if !reject_petition(world, gm, petition_id) {
            send_sm(world, gm, sm_ids::FAILED_TO_CANCEL_PETITION, &[]);
        }
        send_pending_list(world, gm);
    } else if full == "admin_reset_petitions" {
        if world.petitions.any_in_process() {
            send_sm(world, gm, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
            return;
        }
        world.petitions.pending.clear();
        send_pending_list(world, gm);
    } else if full.starts_with("admin_force_peti") {
        let Some(target) = crate::game_loop::combat::target::current_player(world, gm) else {
            send_sm(world, gm, sm_ids::THAT_IS_AN_INCORRECT_TARGET, &[]);
            return;
        };
        let text = full.get(15..).unwrap_or_default().to_string();
        let id = submit_petition(world, target, text, PetitionType::Other);
        accept_petition(world, gm, id);
    }
}

/// Java `PetitionManager.submitPetition`: queue the petition and tell every
/// GM, the line spoken as the petitioner under the name "Petition System".
pub(crate) fn submit_petition(
    world: &mut World,
    petitioner: i32,
    content: String,
    ptype: PetitionType,
) -> i32 {
    let name = player_name_or_empty(world, petitioner);
    let id = world
        .petitions
        .submit(petitioner, name.clone(), content, ptype);
    broadcast_to_gms(
        world,
        petitioner,
        "Petition System",
        &format!("{name} has submitted a new petition."),
    );
    id
}

/// Java `PetitionManager.acceptPetition`: false for an unknown id or one with
/// a responder already. The responder is the GM issuing the command, so
/// `sendResponderPacket`'s offline branch (ending the petition as
/// RESPONDER_MISSING) can't fire here.
pub(crate) fn accept_petition(world: &mut World, gm: i32, id: i32) -> bool {
    let gm_name = player_name_or_empty(world, gm);
    let Some(p) = world.petitions.pending.get_mut(&id) else {
        return false;
    };
    if p.responder.is_some() {
        return false;
    }
    p.responder = Some(gm);
    p.responder_name = Some(gm_name.clone());
    p.state = PetitionState::InProcess;
    let (petitioner, petitioner_name) = (p.petitioner, p.petitioner_name.clone());
    // Petition application accepted (to the petitioner, if online).
    send_sm(
        world,
        petitioner,
        sm_ids::PETITION_APPLICATION_ACCEPTED,
        &[],
    );
    send_sm(
        world,
        gm,
        sm_ids::YOUR_PETITION_APPLICATION_HAS_BEEN_ACCEPTED_RECEIPT_NO_IS_S1,
        &[SmParam::Int(id)],
    );
    send_sm(
        world,
        gm,
        sm_ids::STARTING_PETITION_CONSULTATION_WITH_C1,
        &[SmParam::Text(petitioner_name)],
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&petitioner) {
        p.last_petition_gm_name = Some(gm_name);
    }
    true
}

/// Java `PetitionManager.rejectPetition`: false for an unknown id or one with
/// a responder already; otherwise the GM becomes the responder and the
/// petition ends as RESPONDER_REJECT.
pub(crate) fn reject_petition(world: &mut World, gm: i32, id: i32) -> bool {
    let gm_name = player_name_or_empty(world, gm);
    let Some(p) = world.petitions.pending.get_mut(&id) else {
        return false;
    };
    if p.responder.is_some() {
        return false;
    }
    p.responder = Some(gm);
    p.responder_name = Some(gm_name);
    end_consultation(world, id, PetitionState::ResponderReject);
    true
}

/// Java `DATE_FORMAT` (`yyyy-MM-dd HH:mm`) on a submit time. UTC, as the
/// port is throughout; Java uses the system zone.
fn format_submit_time(millis: i64) -> String {
    let (y, m, d, hh, mm, _) = commons::util::civil_from_millis(millis);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

/// Java `isOnline()` as a font colour: green online, grey not.
fn online_color(world: &World, object_id: i32) -> &'static str {
    if is_online(world, object_id) {
        "00FF00"
    } else {
        "999999"
    }
}

/// Java `PetitionManager.viewPetition`: `petition.htm` for a pending
/// petition, GMs only. A missing page is `setFile`'s "My Text is missing"
/// page.
pub(crate) fn view_petition(world: &World, client_id: u32, gm: i32, id: i32) {
    if !is_gm(world, gm) {
        return;
    }
    let Some(p) = world.petitions.pending.get(&id) else {
        return;
    };
    let path = "data/html/admin/petition.htm";
    let html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}{path}", world.data.root),
    )
    .unwrap_or_else(|| format!("<html><body>My Text is missing:<br>{path}</body></html>"))
    .replace("%petition%", &p.id.to_string())
    .replace("%time%", &format_submit_time(p.submit_time))
    .replace("%type%", p.ptype.as_label())
    .replace("%petitioner%", &p.petitioner_name)
    .replace("%online%", online_color(world, p.petitioner))
    .replace("%text%", &p.content);
    send_to_player(world, gm, sp::npc_html_message(0, &html));
}

/// Java `PetitionManager.sendPendingPetitionList`: the GM's pending-petition
/// table, at most 11 rows, then "There is more pending petition...". Java's
/// row tail writes the type twice, once bare between `</td>` and the next
/// `<td>`; that is kept. Rows go in id order where Java walks a `HashMap`.
pub(crate) fn send_pending_list(world: &World, gm: i32) {
    let mut html = String::from(
        "<html><body><center><table width=270><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center>Petition Menu</center></td><td width=45><button value=\"Back\" action=\"bypass admin_admin7\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br><table width=\"270\"><tr><td><table width=\"270\"><tr><td><button value=\"Reset\" action=\"bypass -h admin_reset_petitions\" width=\"80\" height=\"21\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td align=right><button value=\"Refresh\" action=\"bypass -h admin_view_petitions\" width=\"80\" height=\"21\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br></td></tr>",
    );
    if world.petitions.pending.is_empty() {
        html.push_str("<tr><td>There are no currently pending petitions.</td></tr>");
    } else {
        html.push_str("<tr><td><font color=\"LEVEL\">Current Petitions:</font><br></td></tr>");
    }
    let mut ids: Vec<i32> = world.petitions.pending.keys().copied().collect();
    ids.sort_unstable();
    let mut color = true;
    for (count, id) in ids.into_iter().enumerate() {
        let p = &world.petitions.pending[&id];
        html.push_str(&format!(
            "<tr><td width=\"270\"><table width=\"270\" cellpadding=\"2\" bgcolor={}><tr><td width=\"130\">{}",
            if color { "131210" } else { "444444" },
            format_submit_time(p.submit_time),
        ));
        html.push_str(&format!(
            "</td><td width=\"140\" align=right><font color=\"{}\">{}</font></td></tr>",
            online_color(world, p.petitioner),
            p.petitioner_name,
        ));
        html.push_str("<tr><td width=\"130\">");
        if p.state != PetitionState::InProcess {
            html.push_str(&format!(
                "<table width=\"130\" cellpadding=\"2\"><tr><td><button value=\"View\" action=\"bypass -h admin_view_petition {id}\" width=\"50\" height=\"21\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td><button value=\"Reject\" action=\"bypass -h admin_reject_petition {id}\" width=\"50\" height=\"21\" back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>"
            ));
        } else {
            let responder = p.responder.unwrap_or(0);
            html.push_str(&format!(
                "<font color=\"{}\">{}</font>",
                online_color(world, responder),
                p.responder_name.as_deref().unwrap_or_default(),
            ));
        }
        let label = p.ptype.as_label();
        html.push_str(&format!(
            "</td>{label}<td width=\"140\" align=right>{label}</td></tr></table></td></tr>"
        ));
        color = !color;
        if count + 1 > 10 {
            html.push_str(
                "<tr><td><font color=\"LEVEL\">There is more pending petition...</font><br></td></tr>",
            );
            break;
        }
    }
    html.push_str("</table></center></body></html>");
    send_to_player(world, gm, sp::npc_html_message(0, &html));
}

// --- shared internals -------------------------------------------------------

/// Java `PetitionManager.cancelActivePetition`: end the pending petition the
/// player owns (or, for a responding GM, is handling) with the matching cancel
/// state. Returns whether one was ended.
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

/// Java `Petition.endPetitionConsultation`: notify the participants, prompt the
/// petitioner for feedback, and move the petition from pending to completed.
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
            // Java sends the petitioner a plain "rejected" line here.
            crate::game_loop::helpers::send_message_to_player(
                world,
                petitioner,
                "Your petition was rejected. Please try again later.",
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
            sm_ids::THIS_ENDS_THE_GM_PETITION_CONSULTATION,
            &[],
        );
        send_to_player(world, petitioner, sp::petition_vote());
    }

    world.petitions.completed.insert(id, petition);
}
