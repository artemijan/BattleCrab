//! GM petitions (G31) — port of Java `RequestPetition`/`RequestPetitionCancel`/
//! `RequestPetitionFeedback` + `PetitionManager` + `AdminPetition`. Petitions
//! are in-memory (`World.petitions`); only the post-consultation feedback
//! persists. The `PetitionManager` holds state; the notice/HTML orchestration
//! lives here, where the client sessions are reachable.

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

/// Java `Petition`'s 255-char content cap.
const MAX_CONTENT_LEN: usize = 255;

// --- small send helpers -----------------------------------------------------

fn is_online(world: &World, object_id: i32) -> bool {
    client_for_player(world, object_id).is_some()
}

/// Java `PetitionManager.checkPetitionMessages`, from `EnterWorld` under
/// `PetitioningAllowed`: a petitioner who reconnects with a petition still
/// pending gets its consultation so far replayed.
pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    if !world.cfg.character.petitioning_allowed {
        return;
    }
    // One pending petition per player; the lowest id should there be more.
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

/// Java `AdminData.isGmOnline(false)` — at least one GM *visible in the GM
/// list* is connected. A GM registered hidden (`GMStartupAutoList = False`
/// registers every GM hidden) does not count, so with no listed GM a petition
/// is refused with "no GMs currently visible", as `/gmlist` answers.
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

/// Java `AdminData.broadcastToGMs(new CreatureSay(player, HERO_VOICE, …))` — a
/// `HeroVoice` line to every online GM, hidden or not, named `author` and
/// carrying `speaker`'s object id.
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

// --- client packets ---------------------------------------------------------

/// `RequestPetition` (0x89): a player files a petition (content + type 1-9).
pub(crate) fn on_request_petition(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((sender, (content, type_id))) =
        player_and_fields::<(String, i32)>(world, client_id, body)
    else {
        return;
    };
    let Some(ptype) = PetitionType::from_wire(type_id) else {
        return; // Java: type <= 0 || type >= 10 → drop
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
    // Java asks for `pending == limit`, so a negative limit is never reached.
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
    // `submitPetition` tells the GMs before the petitioner hears back.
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

/// `RequestPetitionFeedback` (0xC9): the petitioner's post-consultation rating —
/// the only petition state that persists (`petition_feedback`).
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
    // `sendResponderPacket` first: a responder who is gone ends the
    // consultation (`RESPONDER_MISSING`) instead of receiving the line.
    match responder {
        Some(r) if is_online(world, r) => line.send_to(world, r),
        Some(_) => end_consultation(world, id, PetitionState::ResponderMissing),
        None => {}
    }
    line.send_to(world, petitioner);
    true
}

// --- GM actions (Java `AdminPetition` + the manager) ------------------------

/// Java `AdminPetition` accept path + `PetitionManager.acceptPetition`: a GM
/// takes a pending petition into consultation.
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
    // Java's order: `isPetitionInProcess(id)` (state IN_PROCESS) is "being
    // processed"; then `acceptPetition` fails — "not under consultation" —
    // for an unknown id or one that already has a responder.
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
    // Petitioner: application accepted. Responder: receipt + consultation start.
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

/// Java `AdminPetition` reject path + `PetitionManager.rejectPetition`.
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

/// Java `AdminPetition` `admin_reset_petitions`: clear the pending queue (unless
/// one is under consultation).
pub(crate) fn reset_petitions(world: &mut World, gm: i32) {
    if world.petitions.any_in_process() {
        send_sm(world, gm, sm_ids::YOUR_PETITION_IS_BEING_PROCESSED, &[]);
        return;
    }
    world.petitions.pending.clear();
    send_pending_list(world, gm);
}

/// `yyyy-MM-dd HH:mm` — the petition pages' `SimpleDateFormat`.
fn format_submit_time(millis: i64) -> String {
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// Java `PetitionManager.viewPetition`: `data/html/admin/petition.htm` filled
/// with the petition. Java pastes the player's text as html, buttons included;
/// here it is only text (`html_text`), and goes in last.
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

/// The name colour the petition pages give a participant: green online, grey
/// not.
fn online_color(world: &World, object_id: i32) -> &'static str {
    if is_online(world, object_id) {
        "00FF00"
    } else {
        "999999"
    }
}

const BUTTON: &str = "back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"";

/// Java `PetitionManager.sendPendingPetitionList`: the GM's pending-petition
/// menu, at most eleven rows and then "There is more pending petition...".
///
/// Round 16 (J): Java writes the type a second time between the cells
/// (`"</td>" + getTypeAsString() + "<td …>"`), stray text outside any cell;
/// the type is shown once, in its cell.
pub(crate) fn send_pending_list(world: &World, gm: i32) {
    let mut body = format!(
        "<html><body><center><table width=270><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 {BUTTON}></td><td width=180><center>Petition Menu</center></td><td width=45><button value=\"Back\" action=\"bypass admin_admin7\" width=45 height=21 {BUTTON}></td></tr></table><br><table width=\"270\"><tr><td><table width=\"270\"><tr><td><button value=\"Reset\" action=\"bypass -h admin_reset_petitions\" width=\"80\" height=\"21\" {BUTTON}></td><td align=right><button value=\"Refresh\" action=\"bypass -h admin_view_petitions\" width=\"80\" height=\"21\" {BUTTON}></td></tr></table><br></td></tr>"
    );
    if world.petitions.pending.is_empty() {
        body.push_str("<tr><td>There are no currently pending petitions.</td></tr>");
    } else {
        body.push_str("<tr><td><font color=\"LEVEL\">Current Petitions:</font><br></td></tr>");
    }
    // Java walks a `FxHashMap<Integer, …>`, which for these small ids is id
    // order.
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

/// `AdminPetition`'s `//force_peti <text>` — submit a petition *as the
/// targeted player* (Java type 9, "GM consultation") and immediately accept
/// it as the issuing GM, opening the consultation chat.
pub(crate) fn force_petition(world: &mut World, gm: i32, target: i32, text: &str) {
    // `submitPetition` makes no pending-petition test: a player may hold
    // several forced petitions at once.
    let Some(ptype) = PetitionType::from_wire(9) else {
        return;
    };
    let name = player_name_or_empty(world, target);
    let pooled = world.alloc_object_id();
    let id = world
        .petitions
        .submit(pooled, target, name.clone(), text.to_string(), ptype);
    // `submitPetition` announces every petition to the GMs, forced or not.
    broadcast_to_gms(
        world,
        target,
        "Petition System",
        &format!("{name} has submitted a new petition."),
    );
    accept_petition(world, gm, id);
}
