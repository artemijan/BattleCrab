//! Mentoring: Java's `MentorManager`, the five `clientpackets/mentoring`
//! handlers, and the listener half of the MentorGuide script
//! (`ai/others/MentorGuide`), whose NPC half is [`crate::scripts::mentor_guide`].
//!
//! An awakened character (`SIXTH_CLASS_GROUP`) offers to mentor someone below
//! level 86 on their main class. Once the offer is accepted the mentee gets the
//! mentoring buffs and a summon skill, the mentor a buff and three skills, and
//! each level the mentee reaches can mail the mentor Mentee's Marks. The bond
//! ends when the mentee awakens or passes level 85 (graduation), or when either
//! side cancels it; both leave the mentor a penalty before the next mentee.
//!
//! Java bugs fixed here (`docs/PLAN_SALVATION.md`):
//! * F103: the mentor's skills are taken away once their last mentee goes.
//!   Java tests `getMentees(id) == null`, which an empty list never is.
//! * F104: the graduation message to the mentee names the mentor, not the
//!   mentee.
//! * F106: a mentee who cancels tells the mentor the mentee's name, not the
//!   mentor's own, and an offline mentor no longer throws.
//! * F107: `ListMenteeWaiting` pages the candidates 64 at a time. Java writes
//!   every candidate on page 1, nothing after it, and a count of `size % 64`.
//! * F108: a penalty given to an offline mentor is saved.
//! * F109: the mentoring skills reach the client's skill window when they are
//!   granted or taken.

use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::mentoring::MemberInfo;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// The mentee's Mentor's Guidance, kept only while the mentor is online.
pub(crate) const MENTEE_BUFFS: [i32; 1] = [9233];
/// The mentee's songs and sonatas, kept whether or not the mentor is online.
pub(crate) const MENTEE_BUFFS_WITHOUT_MENTOR_ONLINE: [i32; 7] =
    [9227, 9228, 9230, 9231, 17082, 17083, 17084];
/// The mentor's Mentee's Appreciation.
pub(crate) const MENTOR_BUFFS: [i32; 1] = [9256];
/// Mentee's Mentor Summon.
pub(crate) const MENTEE_MENTOR_SUMMON: i32 = 9379;
/// The mentor's Knight's, Wizard's and Warrior's Harmony.
pub(crate) const MENTOR_SKILLS: [i32; 3] = [9376, 9377, 9378];

const MENTEE_CERT: i32 = 33800;
const MENTEE_MARK: i32 = 33804;
const MENTEE_HEADPHONE: i32 = 34759;
/// `MAX_LEVEL`: a mentee above it graduates.
const MAX_LEVEL: i32 = 85;
/// `ListMenteeWaiting.PLAYERS_PER_PAGE`.
const PLAYERS_PER_PAGE: usize = 64;
/// The 5-minute `REMOVE_BUFFS` timer.
const REMOVE_BUFFS_DELAY_MS: u64 = 5 * 60 * 1000;
const MENTEE_REWARD_LV_VAR: &str = "MENTEE_REWARD_LV";

const LEVEL_UP_TITLE: &str = "Mentee coin from Mentee leveling";
const MENTEE_ADDED_TITLE: &str = "Congratulations on becoming a mentee.";
const MENTEE_ADDED_BODY: &str = "Greetings. This is the Mentor Guide.\n\nYou will experience a world of unlimited adventures with your mentor, Exciting, isn't it?\n\nWhen you graduate from mentee status (upon awakening at level 85), you will receive a Mentee Certificate. If you bring it to me, I will give you a Diploma that you can exchange for R-grade equipment.";
const MENTEE_GRADUATE_TITLE: &str = "Congratulations on your graduation";
const MENTEE_GRADUATE_BODY: &str = "Greetings! This is the Mentor Guide.\nCongratulations!  Did you enjoy the time with a mentor? Here is a Mentee Certificate for graduating.\n\nFind me in town, and I'll give you a Diploma if you show me your Mentee Certificatee. You'll also get a small graduation gift!\n\nNow, on to your next Adventure!";

/// Whether this skill is one of the mentoring skills the script grants with
/// `addSkill(skill, false)`: never saved, granted again at login.
pub(crate) fn is_mentoring_skill(skill_id: i32) -> bool {
    skill_id == MENTEE_MENTOR_SUMMON || MENTOR_SKILLS.contains(&skill_id)
}

// ---------------------------------------------------------------------------
// MentorManager
// ---------------------------------------------------------------------------

/// `MentorManager.load`, from the boot event.
pub(crate) fn on_loaded(
    world: &mut World,
    pairs: Vec<(i32, i32)>,
    infos: Vec<(i32, String, i32, i32)>,
) {
    tracing::info!("GameLoop: loaded {} mentoring bonds.", pairs.len());
    for (object_id, name, class_id, level) in infos {
        world.mentoring.set_info(MemberInfo {
            object_id,
            name,
            class_id,
            level,
        });
    }
    for (mentor, mentee) in pairs {
        world.mentoring.add(mentor, mentee);
    }
}

/// `Player.isMentor()`.
pub(crate) fn is_mentor(world: &World, object_id: i32) -> bool {
    world.mentoring.is_mentor(object_id)
}

/// `Player.isMentee()`.
pub(crate) fn is_mentee(world: &World, object_id: i32) -> bool {
    world.mentoring.is_mentee(object_id)
}

/// `Mentee.isOnline()`: in the world, offline shops included.
fn is_online(world: &World, object_id: i32) -> bool {
    world.objects.has_component::<Player>(&object_id)
}

/// `Mentee.isOnlineInt()`: 1 online, 2 in offline mode, 0 out.
fn online_int(world: &World, object_id: i32) -> i32 {
    if !is_online(world, object_id) {
        0
    } else if crate::game_loop::commerce::offline_trade::is_offline_trader(world, object_id) {
        2
    } else {
        1
    }
}

/// The `Mentee` view of a character: live while online, the cached row
/// otherwise.
fn member(world: &World, object_id: i32) -> Option<MemberInfo> {
    if let Some(p) = world.objects.get_component::<Player>(&object_id) {
        return Some(MemberInfo {
            object_id,
            name: p.name.clone(),
            class_id: p.class_id,
            level: p.level,
        });
    }
    world.mentoring.info(object_id).cloned()
}

/// Keep the cached row in step with an online character.
fn remember(world: &mut World, object_id: i32) {
    if let Some(info) = member(world, object_id) {
        world.mentoring.set_info(info);
    }
}

fn is_awakened(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| {
            world
                .data
                .categories
                .contains("SIXTH_CLASS_GROUP", p.class_id)
        })
}

fn penalty_var(mentor: i32) -> String {
    format!("Mentor-Penalty-{mentor}")
}

/// `MentorManager.getMentorPenalty`, for an online mentor (the only one it is
/// ever asked about).
fn mentor_penalty(world: &World, mentor: i32) -> i64 {
    helpers::player_var(world, mentor, &penalty_var(mentor))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// `MentorManager.setPenalty`. Java builds a fresh `PlayerVariables` for an
/// offline mentor and never stores it; the row is written here (F108).
fn set_penalty(world: &mut World, mentor: i32, penalty_ms: i64) {
    let value = (commons::util::now_millis() + penalty_ms).to_string();
    let var = penalty_var(mentor);
    if !helpers::set_player_var(world, mentor, &var, value.clone()) {
        let _ = world.db.send(DbCommand::StoreCharVar {
            char_id: mentor,
            var,
            value,
        });
    }
}

/// `MentorManager.deleteMentor`: the row and the bond.
fn delete_bond(world: &mut World, mentor: i32, mentee: i32) {
    let _ = world.db.send(DbCommand::DeleteMentee {
        mentor_id: mentor,
        char_id: mentee,
    });
    world.mentoring.remove(mentor, mentee);
}

/// `isAllMenteesOffline(mentor, menteeId)`: every mentee but this one is out.
fn all_mentees_offline(world: &World, mentor: i32, except: i32) -> bool {
    !world
        .mentoring
        .mentees_of(mentor)
        .iter()
        .any(|&m| m != except && is_online(world, m))
}

fn has_online_mentees(world: &World, mentor: i32) -> bool {
    world
        .mentoring
        .mentees_of(mentor)
        .iter()
        .any(|&m| is_online(world, m))
}

/// The ids of the player's live buffs whose skill `isMentoring`.
fn mentoring_buffs(world: &World, object_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&object_id)
        .map(|b| {
            b.0.iter()
                .filter(|b| {
                    world
                        .data
                        .skill_data
                        .get(b.skill_id, b.skill_level)
                        .is_some_and(|s| s.is_mentoring)
                })
                .map(|b| b.skill_id)
                .collect()
        })
        .unwrap_or_default()
}

/// `MentorManager.cancelAllMentoringBuffs`.
pub(crate) fn cancel_all_mentoring_buffs(world: &mut World, object_id: i32) {
    for skill_id in mentoring_buffs(world, object_id) {
        crate::game_loop::skills::effects::handle_buff_expire(world, object_id, skill_id);
    }
}

/// `skill.applyEffects(player, player)` for each of the level-1 skills.
fn apply_self(world: &mut World, object_id: i32, skills: &[i32]) {
    if !is_online(world, object_id) {
        return;
    }
    for &id in skills {
        if let Some(skill) = world.data.skill_data.get(id, 1).cloned() {
            crate::game_loop::skills::effects::apply_skill_effects(
                world, object_id, object_id, &skill,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Packets
// ---------------------------------------------------------------------------

/// `new ExMentorList(player)`.
fn mentor_list(world: &World, object_id: i32) -> Vec<u8> {
    let (kind, others): (i32, Vec<i32>) = if is_mentor(world, object_id) {
        (1, world.mentoring.mentees_of(object_id).to_vec())
    } else if let Some(mentor) = world.mentoring.mentor_of(object_id) {
        (2, vec![mentor])
    } else if is_awakened(world, object_id) {
        (1, Vec::new())
    } else {
        (0, Vec::new())
    };
    let rows: Vec<sp::MentorListRow> = others
        .into_iter()
        .filter_map(|oid| {
            let m = member(world, oid)?;
            Some(sp::MentorListRow {
                object_id: oid,
                name: m.name,
                class_id: m.class_id,
                level: m.level,
                online: online_int(world, oid),
            })
        })
        .collect();
    sp::ex_mentor_list(kind, &rows)
}

fn send_mentor_list(world: &World, object_id: i32) {
    if is_online(world, object_id) {
        helpers::send_to_player(world, object_id, mentor_list(world, object_id));
    }
}

fn send_named(world: &World, to: i32, message_id: i16, name: &str) {
    helpers::send_sm_to_player(world, to, message_id, &[SmParam::Text(name.to_string())]);
}

fn name_of(world: &World, object_id: i32) -> String {
    member(world, object_id).map(|m| m.name).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Client packets
// ---------------------------------------------------------------------------

/// `ConfirmMenteeAdd.validate`: the checks in Java's order, each answering the
/// mentor.
fn validate(world: &World, mentor: i32, mentee: i32) -> bool {
    let sm = |id| helpers::send_sm_bare_to_player(world, mentor, id);
    let Some(mentee_player) = world.objects.get_component::<Player>(&mentee) else {
        sm(sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return false;
    };
    if !is_awakened(world, mentor) {
        sm(sm_ids::YOU_MUST_AWAKEN_IN_ORDER_TO_BECOME_A_MENTOR);
        return false;
    }
    let now = commons::util::now_millis();
    let penalty = mentor_penalty(world, mentor);
    if penalty > now {
        let mut remaining = (penalty - now) / 1000;
        let days = remaining / 86_400;
        remaining %= 86_400;
        let hours = remaining / 3600;
        remaining %= 3600;
        let minutes = remaining / 60;
        helpers::send_sm_to_player(
            world,
            mentor,
            sm_ids::YOU_CAN_BOND_WITH_A_NEW_MENTEE_IN_S1_D_S2_HR_S3_MIN,
            &[
                SmParam::Int(days as i32),
                SmParam::Int(hours as i32),
                SmParam::Int(minutes as i32),
            ],
        );
        return false;
    }
    if mentor == mentee {
        sm(sm_ids::YOU_CANNOT_BECOME_YOUR_OWN_MENTEE);
        return false;
    }
    if mentee_player.level >= 86 {
        send_named(
            world,
            mentor,
            sm_ids::S1_IS_ABOVE_LEVEL_85_AND_CANNOT_BECOME_A_MENTEE,
            &mentee_player.name,
        );
        return false;
    }
    if mentee_player.is_subclass_active() {
        sm(sm_ids::INVITATION_CAN_OCCUR_ONLY_WHEN_THE_MENTEE_IS_IN_MAIN_CLASS_STATUS);
        return false;
    }
    if world.mentoring.mentees_of(mentor).len() >= 3 {
        sm(sm_ids::A_MENTOR_CAN_HAVE_UP_TO_3_MENTEES_AT_THE_SAME_TIME);
        return false;
    }
    if is_mentee(world, mentee) {
        send_named(
            world,
            mentor,
            sm_ids::S1_ALREADY_HAS_A_MENTOR,
            &mentee_player.name,
        );
        return false;
    }
    true
}

/// `RequestMenteeAdd` (ex 0xB7): offer to mentor a player by name.
pub(crate) fn handle_request_mentee_add(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some(target) = r.read_string() else {
        return;
    };
    let Some(mentor) = world.player_oid(client_id) else {
        return;
    };
    let Some((_, mentee)) = crate::game_loop::party::find_player_by_name(world, &target) else {
        return;
    };
    if !validate(world, mentor, mentee) {
        return;
    }
    let mentee_name = name_of(world, mentee);
    send_named(
        world,
        mentor,
        sm_ids::YOU_HAVE_OFFERED_TO_BECOME_S1_S_MENTOR,
        &mentee_name,
    );
    if let Some(p) = world.objects.get_component::<Player>(&mentor) {
        let pkt = sp::ex_mentor_add(&p.name, p.class_id, p.level);
        helpers::send_to_player(world, mentee, pkt);
    }
}

/// `ConfirmMenteeAdd` (ex 0xB4): the would-be mentee's answer.
pub(crate) fn handle_confirm_mentee_add(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(confirmed), Some(mentor_name)) = (r.read_i32(), r.read_string()) else {
        return;
    };
    let Some(mentee) = world.player_oid(client_id) else {
        return;
    };
    let Some((_, mentor)) = crate::game_loop::party::find_player_by_name(world, &mentor_name)
    else {
        return;
    };
    if confirmed == 0 {
        let (mentor_name, mentee_name) = (name_of(world, mentor), name_of(world, mentee));
        send_named(
            world,
            mentee,
            sm_ids::YOU_HAVE_DECLINED_S1_S_MENTORING_OFFER,
            &mentor_name,
        );
        send_named(
            world,
            mentor,
            sm_ids::S1_HAS_DECLINED_BECOMING_YOUR_MENTEE,
            &mentee_name,
        );
        return;
    }
    if !validate(world, mentor, mentee) {
        return;
    }
    let _ = world.db.send(DbCommand::InsertMentee {
        char_id: mentee,
        mentor_id: mentor,
    });
    world.mentoring.add(mentor, mentee);
    remember(world, mentor);
    remember(world, mentee);
    let (mentor_name, mentee_name) = (name_of(world, mentor), name_of(world, mentee));
    send_named(
        world,
        mentor,
        sm_ids::FROM_NOW_ON_S1_WILL_BE_YOUR_MENTEE,
        &mentee_name,
    );
    send_mentor_list(world, mentor);
    send_named(
        world,
        mentee,
        sm_ids::FROM_NOW_ON_S1_WILL_BE_YOUR_MENTOR,
        &mentor_name,
    );
    send_mentor_list(world, mentee);
    // `OnPlayerMenteeAdd`, notified asynchronously in Java: after the above.
    on_mentee_added(world, mentor, mentee);
}

/// `RequestMentorCancel` (ex 0xB5): either side ends the bond.
pub(crate) fn handle_request_mentor_cancel(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(confirmed), Some(name)) = (r.read_i32(), r.read_string()) else {
        return;
    };
    if confirmed != 1 {
        return;
    }
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(other) = crate::game_loop::mail::char_id_by_name(world, &name) else {
        return;
    };
    let leave = world.cfg.character.mentor_penalty_for_mentee_leave;
    if is_mentor(world, player) {
        if !world.mentoring.is_pair(player, other) {
            return;
        }
        cancel_all_mentoring_buffs(world, other);
        if all_mentees_offline(world, player, other) {
            cancel_all_mentoring_buffs(world, player);
        }
        send_named(
            world,
            player,
            sm_ids::THE_MENTORING_RELATIONSHIP_WITH_S1_HAS_BEEN_CANCELED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_TWO_DAYS,
            &name,
        );
        set_penalty(world, player, leave);
        delete_bond(world, player, other);
        on_mentee_removed(world, player, other);
    } else if let Some(mentor) = world.mentoring.mentor_of(player) {
        if mentor != other {
            return;
        }
        cancel_all_mentoring_buffs(world, player);
        if all_mentees_offline(world, mentor, player) {
            cancel_all_mentoring_buffs(world, mentor);
        }
        set_penalty(world, mentor, leave);
        delete_bond(world, mentor, player);
        on_mentee_left(world, mentor, player);
        // F106: the mentee's name, and only to an online mentor.
        let mentee_name = name_of(world, player);
        send_named(
            world,
            mentor,
            sm_ids::THE_MENTORING_RELATIONSHIP_WITH_S1_HAS_BEEN_CANCELED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_TWO_DAYS,
            &mentee_name,
        );
    }
}

/// `RequestMentorList` (ex 0xB6).
pub(crate) fn handle_request_mentor_list(world: &mut World, client_id: u32, _body: &[u8]) {
    if let Some(oid) = world.player_oid(client_id) {
        send_mentor_list(world, oid);
    }
}

/// `RequestMenteeWaitingList` (ex 0xB8): players in a level range who could
/// take a mentor, one page of them (F107).
pub(crate) fn handle_request_mentee_waiting_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(page), Some(min_level), Some(max_level)) = (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let mut ids: Vec<i32> = world.in_game_player_oids().collect();
    ids.extend(world.offline_traders.keys().copied());
    let candidates: Vec<(String, i32, i32)> = ids
        .into_iter()
        .filter(|&id| !is_mentee(world, id) && !is_mentor(world, id) && !is_awakened(world, id))
        .filter_map(|id| world.objects.get_component::<Player>(&id))
        .filter(|p| p.level >= min_level && p.level <= max_level)
        .map(|p| (p.name.clone(), p.class_id, p.level))
        .collect();
    let start = usize::try_from(page.max(1) - 1).unwrap_or(0) * PLAYERS_PER_PAGE;
    let shown: Vec<(String, i32, i32)> = candidates
        .iter()
        .skip(start)
        .take(PLAYERS_PER_PAGE)
        .cloned()
        .collect();
    helpers::send_to_player(
        world,
        oid,
        sp::list_mentee_waiting(candidates.len(), &shown),
    );
}

// ---------------------------------------------------------------------------
// MentorGuide's listeners
// ---------------------------------------------------------------------------

/// `handleMenteeSkills`.
fn give_mentee_skill(world: &mut World, mentee: i32) {
    give_skills(world, mentee, &[MENTEE_MENTOR_SUMMON]);
}

/// `handleMentorSkills`: all three, unless the first is already known.
fn give_mentor_skills(world: &mut World, mentor: i32) {
    give_skills(world, mentor, &MENTOR_SKILLS);
}

fn give_skills(world: &mut World, oid: i32, ids: &[i32]) {
    let Some(book) = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&oid)
    else {
        return;
    };
    if book.0.contains_key(&ids[0]) {
        return;
    }
    for &id in ids {
        book.0.insert(id, 1);
    }
    // F109: Java's `addSkill` alone leaves the skill window stale.
    crate::game_loop::admin::refresh_skill_list(world, oid);
}

fn take_skills(world: &mut World, oid: i32, ids: &[i32]) {
    if !is_online(world, oid) {
        return;
    }
    for &id in ids {
        crate::game_loop::skills::remove_player_skill(world, oid, id);
    }
    crate::game_loop::admin::refresh_skill_list(world, oid);
}

/// `mail(objectId, title, body, MENTOR_NPC, item × amount)`.
fn send_mail(world: &mut World, to: i32, title: &str, body: String, item_id: i32, count: i64) {
    crate::game_loop::mail::send_system_mail(
        world,
        to,
        title.to_string(),
        body,
        crate::model::mail::MailType::MentorNpc,
        (item_id, count),
    );
}

/// `onMenteeAdded`.
fn on_mentee_added(world: &mut World, mentor: i32, mentee: i32) {
    apply_self(world, mentor, &MENTOR_BUFFS);
    apply_self(world, mentee, &MENTEE_BUFFS);
    apply_self(world, mentee, &MENTEE_BUFFS_WITHOUT_MENTOR_ONLINE);
    send_mentor_list(world, mentor);
    give_mentee_skill(world, mentee);
    give_mentor_skills(world, mentor);
    send_mail(
        world,
        mentee,
        MENTEE_ADDED_TITLE,
        MENTEE_ADDED_BODY.to_string(),
        MENTEE_HEADPHONE,
        1,
    );
}

/// Enter-world: `OnPlayerMenteeStatus(true)` or `OnPlayerMentorStatus(true)`.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    if is_mentee(world, oid) {
        remember(world, oid);
        on_mentee_online(world, oid);
    } else if is_mentor(world, oid) {
        remember(world, oid);
        on_mentor_online(world, oid);
    }
}

/// Logout: `OnPlayerMenteeStatus(false)` or `OnPlayerMentorStatus(false)`,
/// while the player is still in the world.
pub(crate) fn on_logout(world: &mut World, oid: i32) {
    if is_mentee(world, oid) {
        remember(world, oid);
        on_mentee_offline(world, oid);
    } else if is_mentor(world, oid) {
        remember(world, oid);
        on_mentor_offline(world, oid);
    }
}

fn on_mentee_online(world: &mut World, mentee: i32) {
    if let Some(mentor) = world.mentoring.mentor_of(mentee) {
        apply_self(world, mentee, &MENTEE_BUFFS_WITHOUT_MENTOR_ONLINE);
        if is_online(world, mentor) {
            if mentoring_buffs(world, mentor).len() != MENTOR_BUFFS.len() {
                apply_self(world, mentor, &MENTOR_BUFFS);
            }
            apply_self(world, mentee, &MENTEE_BUFFS);
            give_mentee_skill(world, mentee);
            let name = name_of(world, mentee);
            send_named(world, mentor, sm_ids::YOUR_MENTEE_S1_HAS_CONNECTED, &name);
            send_mentor_list(world, mentor);
        }
    }
    send_mentor_list(world, mentee);
}

fn on_mentee_offline(world: &mut World, mentee: i32) {
    let Some(mentor) = world.mentoring.mentor_of(mentee) else {
        return;
    };
    if !is_online(world, mentor) {
        return;
    }
    if all_mentees_offline(world, mentor, mentee) {
        cancel_all_mentoring_buffs(world, mentor);
    }
    let name = name_of(world, mentee);
    send_named(
        world,
        mentor,
        sm_ids::YOUR_MENTEE_S1_HAS_DISCONNECTED,
        &name,
    );
    // The leaving mentee is still in the world, so the list shows them online,
    // as Java's (sent before `deleteMe` takes the player out) does.
    send_mentor_list(world, mentor);
}

fn on_mentor_online(world: &mut World, mentor: i32) {
    // `cancelQuestTimer("REMOVE_BUFFS " + id)`.
    world.mentoring.removal_timers.remove(&mentor);
    let name = name_of(world, mentor);
    for mentee in world.mentoring.mentees_of(mentor).to_vec() {
        if !is_online(world, mentee) {
            continue;
        }
        if mentoring_buffs(world, mentee).len() != MENTEE_BUFFS.len() {
            apply_self(world, mentee, &MENTEE_BUFFS);
        }
        send_named(world, mentee, sm_ids::YOUR_MENTOR_S1_HAS_CONNECTED, &name);
        send_mentor_list(world, mentee);
    }
    if has_online_mentees(world, mentor) {
        apply_self(world, mentor, &MENTOR_BUFFS);
    }
    give_mentor_skills(world, mentor);
    send_mentor_list(world, mentor);
}

fn on_mentor_offline(world: &mut World, mentor: i32) {
    // `startQuestTimer("REMOVE_BUFFS " + id, 5 min)`; a second start while one
    // is pending replaces it, as a quest timer of the same name would not, but
    // both fire to the same effect.
    let seq = world.mentoring.next_timer_seq;
    world.mentoring.next_timer_seq += 1;
    world.mentoring.removal_timers.insert(mentor, seq);
    let fire_at = world.tick + crate::scheduler::ms_to_ticks(REMOVE_BUFFS_DELAY_MS);
    world.scheduler.schedule(
        fire_at,
        crate::scheduler::ScheduledTask::MentorBuffsRemoval { mentor, seq },
    );
    let name = name_of(world, mentor);
    for mentee in world.mentoring.mentees_of(mentor).to_vec() {
        if is_online(world, mentee) {
            send_named(
                world,
                mentee,
                sm_ids::YOUR_MENTOR_S1_HAS_DISCONNECTED,
                &name,
            );
            send_mentor_list(world, mentee);
        }
    }
}

/// The `REMOVE_BUFFS <mentorId>` timer: the online mentees lose Mentor's
/// Guidance and get their list.
pub(crate) fn handle_remove_buffs(world: &mut World, mentor: i32, seq: u64) {
    if world.mentoring.removal_timers.get(&mentor) != Some(&seq) {
        return;
    }
    world.mentoring.removal_timers.remove(&mentor);
    for mentee in world.mentoring.mentees_of(mentor).to_vec() {
        if !is_online(world, mentee) {
            continue;
        }
        for id in MENTEE_BUFFS {
            crate::game_loop::skills::effects::handle_buff_expire(world, mentee, id);
        }
        send_mentor_list(world, mentee);
    }
}

/// `onProfessionChange` (`OnPlayerProfessionChange`, fired from
/// `setClassTemplate`).
pub(crate) fn on_profession_change(world: &mut World, oid: i32) {
    if is_mentor(world, oid) {
        give_mentor_skills(world, oid);
        return;
    }
    if !is_mentee(world, oid) {
        return;
    }
    give_mentee_skill(world, oid);
    if is_awakened(world, oid) {
        graduate(world, oid);
    }
}

/// `onLevelIncreased` (`OnPlayerLevelChanged`).
pub(crate) fn on_level_changed(world: &mut World, oid: i32) {
    if !is_mentee(world, oid) {
        return;
    }
    check_level_for_reward(world, oid);
    let level = helpers::level_of(world, oid).unwrap_or(0);
    if level > MAX_LEVEL {
        graduate(world, oid);
    } else if let Some(mentor) = world.mentoring.mentor_of(oid) {
        send_mentor_list(world, mentor);
    }
}

/// `checkLevelForReward`: coins for the mentor, once per level.
fn check_level_for_reward(world: &mut World, mentee: i32) {
    let level = helpers::level_of(world, mentee).unwrap_or(0);
    let Some(amount) = world.data.mentor_coins.get(level) else {
        return;
    };
    let Some(mentor) = world.mentoring.mentor_of(mentee) else {
        return;
    };
    if amount > 0 && helpers::player_var_int(world, mentee, MENTEE_REWARD_LV_VAR, 0) < level {
        helpers::set_player_var_int(world, mentee, MENTEE_REWARD_LV_VAR, level);
        let body = format!(
            "Your mentee {} has reached level {level}, so you are receiving some Mentee Coin. After Mentee Coin has successfully been removed and placed into your inventory please be sure to delete this letter. If your mailbox is full when any future letters are sent to you cannot be delivered and you will not receive these items.",
            name_of(world, mentee)
        );
        send_mail(
            world,
            mentor,
            LEVEL_UP_TITLE,
            body,
            MENTEE_MARK,
            i64::from(amount),
        );
    }
}

/// `handleGraduateMentee`.
fn graduate(world: &mut World, mentee: i32) {
    cancel_all_mentoring_buffs(world, mentee);
    let Some(mentor) = world.mentoring.mentor_of(mentee) else {
        return;
    };
    let complete = world.cfg.character.mentor_penalty_for_mentee_complete;
    set_penalty(world, mentor, complete);
    delete_bond(world, mentor, mentee);
    let mentee_name = name_of(world, mentee);
    if is_online(world, mentor) {
        send_named(
            world,
            mentor,
            sm_ids::S1_HAS_AWAKENED_AND_THE_MENTOR_MENTEE_RELATIONSHIP_HAS_ENDED_THE_MENTOR_CANNOT_OBTAIN_ANOTHER_MENTEE_FOR_ONE_DAY_AFTER_THE_MENTEE_S_GRADUATION,
            &mentee_name,
        );
        if all_mentees_offline(world, mentor, mentee) {
            cancel_all_mentoring_buffs(world, mentor);
        }
        send_mentor_list(world, mentor);
    }
    take_skills(world, mentee, &[MENTEE_MENTOR_SUMMON]);
    // Java does not take the mentor's skills here even when this was the last
    // mentee; `onProfessionChange`/login only ever add them. Kept.
    send_mentor_list(world, mentee);
    // F104: the mentor's name, which the message asks for.
    let mentor_name = name_of(world, mentor);
    send_named(
        world,
        mentee,
        sm_ids::YOUR_MENTOR_MENTEE_RELATIONSHIP_WITH_YOUR_MENTOR_S1_HAS_ENDED_AS_YOU_ARE_AN_AWAKENED_CHARACTER_OF_LV_85_OR_ABOVE_YOU_CAN_NO_LONGER_BE_PAIRED_WITH_A_MENTOR,
        &mentor_name,
    );
    send_mail(
        world,
        mentee,
        MENTEE_GRADUATE_TITLE,
        MENTEE_GRADUATE_BODY.to_string(),
        MENTEE_CERT,
        1,
    );
}

/// `onMenteeLeft`: the mentee cancelled.
fn on_mentee_left(world: &mut World, mentor: i32, mentee: i32) {
    take_skills(world, mentee, &[MENTEE_MENTOR_SUMMON]);
    // F103: Java's `getMentees(id) == null` is never true.
    if is_online(world, mentor) && world.mentoring.mentees_of(mentor).is_empty() {
        take_skills(world, mentor, &MENTOR_SKILLS);
        send_mentor_list(world, mentor);
    }
    send_mentor_list(world, mentee);
}

/// `onMenteeRemove`: the mentor cancelled.
fn on_mentee_removed(world: &mut World, mentor: i32, mentee: i32) {
    if is_online(world, mentee) {
        take_skills(world, mentee, &[MENTEE_MENTOR_SUMMON]);
        send_mentor_list(world, mentee);
    }
    // F103, as in `on_mentee_left`.
    if world.mentoring.mentees_of(mentor).is_empty() {
        take_skills(world, mentor, &MENTOR_SKILLS);
    }
    send_mentor_list(world, mentor);
}
