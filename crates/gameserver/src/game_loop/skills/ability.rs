//! The ability tree (`clientpackets/ability`): one point a level past 84,
//! spent on `abilitySkillTree.xml` in three trees, reset for SP.
//!
//! The points spent are a per-class variable (`ABILITY_POINTS_USED` on the
//! base class, `ABILITY_POINTS_DUAL_CLASS_USED` on the dual class); a plain
//! subclass has no ability tree. A learn or reset holds Java's
//! `AbilityLearnRequest` for 300 ms, until its follow-up packets go out:
//! another learn or reset in that window is ignored.

use commons::network::PacketReader;
use commons::unsigned::ToUnsigned;

use crate::game_loop::character::subclass;
use crate::game_loop::helpers::{self, send_sm_to_player, send_to_player, set_player_var_int};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::player::{
    ABILITY_POINTS_USED_DUAL_CLASS, ABILITY_POINTS_USED_MAIN_CLASS,
};
use data::model::components::skills::{AbilityLearnRequest, SkillBook};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, sm_ids};

/// `RequestAcquireAbilityList.TREE_SIZE`.
const TREE_SIZE: usize = 3;

/// The 300 ms `ThreadPool.schedule` the learn and the reset end with.
const FOLLOW_UP_MS: u64 = 300;

const ABILITY_MIN_LEVEL: i32 = 85;

fn player(world: &World, oid: i32) -> Option<&data::model::Player> {
    world.objects.get_component::<data::model::Player>(&oid)
}

fn ability_points(level: i32) -> i32 {
    (level - 84).max(0)
}

fn used_var(world: &World, oid: i32) -> &'static str {
    if player(world, oid).is_some_and(data::model::Player::is_dual_class_active) {
        ABILITY_POINTS_USED_DUAL_CLASS
    } else {
        ABILITY_POINTS_USED_MAIN_CLASS
    }
}

/// `getAbilityPointsUsed()`.
pub(crate) fn ability_points_used(world: &World, oid: i32) -> i32 {
    helpers::player_var_int(world, oid, used_var(world, oid), 0)
}

/// `setAbilityPointsUsed(points)`: every call notifies
/// `ON_PLAYER_ABILITY_POINTS_CHANGED` — each learned skill, the reset's zero
/// and the delevel's. Java's notify is async, so the listener reads the new
/// value; here it runs after the write.
pub(crate) fn set_ability_points_used(world: &mut World, oid: i32, points: i32) {
    let var = used_var(world, oid);
    set_player_var_int(world, oid, var, points);
    crate::game_loop::quests::notify_ability_points_changed(world, oid);
}

fn skill_level(world: &World, oid: i32, id: i32) -> i32 {
    crate::game_loop::skills::known_level(world, oid, id).unwrap_or(0)
}

/// `(isSubClassActive() && !isDualClassActive())`: a plain subclass.
fn on_plain_subclass(world: &World, oid: i32) -> bool {
    player(world, oid).is_some_and(|p| p.is_subclass_active() && !p.is_dual_class_active())
}

/// `isAwakenedClass()`.
fn is_awakened(world: &World, oid: i32) -> bool {
    player(world, oid).is_some_and(|p| {
        world
            .data
            .categories
            .contains("SIXTH_CLASS_GROUP", p.class_id)
    })
}

/// `new ExAcquireAPSkillList(player)`.
pub(crate) fn send_ap_skill_list(world: &World, oid: i32) {
    let Some(p) = player(world, oid) else {
        return;
    };
    let enable =
        (!p.is_subclass_active() || p.is_dual_class_active()) && p.level >= ABILITY_MIN_LEVEL;
    let skills = world
        .data
        .skill_trees
        .known_ability_skills(&super::acquire::known(world, oid));
    send_to_player(
        world,
        oid,
        server_packets::ex_acquire_ap_skill_list(
            enable,
            world.cfg.character.ability_points_reset_sp,
            ability_points(p.level),
            ability_points_used(world, oid),
            &skills,
        ),
    );
}

/// `Player.removeSkill(skill)`: out of the book, its effects stopped, its
/// shortcuts gone.
fn remove_skill(world: &mut World, oid: i32, id: i32) {
    super::remove_player_skill(world, oid, id);
    crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, id);
}

/// Every ability skill known, at any level, removed (`removeSkill(skill)`).
fn remove_ability_skills(world: &mut World, oid: i32) {
    let book = super::acquire::known(world, oid);
    let mut ids: Vec<i32> = world
        .data
        .skill_trees
        .ability_tree()
        .iter()
        .map(|s| s.skill_id)
        .filter(|id| book.contains_key(id))
        .collect();
    ids.dedup();
    for id in ids {
        remove_skill(world, oid, id);
    }
}

/// The community board delevel's `DelevelRemoveAbilities`: the ability
/// skills gone, the points unspent, the window told.
pub(crate) fn reset_abilities(world: &mut World, oid: i32) {
    remove_ability_skills(world, oid);
    set_ability_points_used(world, oid, 0);
    send_ap_skill_list(world, oid);
}

/// `restoreSkills`' tail: more ability skills than the points spent (or than
/// the level cap allows) drops them all. Java removes them with
/// `store=false`, keeping the rows; here the book is what gets saved, so the
/// rows go too, which Java's next login would have repeated anyway.
pub(crate) fn check_ability_skill_count(world: &mut World, oid: i32) -> bool {
    let skills = world
        .data
        .skill_trees
        .known_ability_skills(&super::acquire::known(world, oid));
    let count = skills.len() as i32;
    let max = world.cfg.character.maximum_player_level - ABILITY_MIN_LEVEL;
    if count > max || count > ability_points_used(world, oid) {
        for &(id, _) in &skills {
            remove_skill(world, oid, id);
        }
        return !skills.is_empty();
    }
    false
}

/// `RequestAbilityList`.
pub(crate) fn handle_request_ability_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if on_plain_subclass(world, oid) {
        return;
    }
    if player(world, oid).is_some_and(|p| p.level < ABILITY_MIN_LEVEL) {
        send_sm_to_player(world, oid, sm_ids::REACH_LEVEL_85_TO_USE_THE_ABILITY, &[]);
        return;
    }
    send_ap_skill_list(world, oid);
    crate::game_loop::admin::refresh_skill_list(world, oid);
}

/// `RequestAbilityWndOpen` / `RequestAbilityWndClose`.
pub(crate) fn handle_request_ability_wnd(world: &mut World, client_id: u32, open: bool) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if player(world, oid).is_some_and(|p| p.level < ABILITY_MIN_LEVEL) {
        send_sm_to_player(world, oid, sm_ids::REACH_LEVEL_85_TO_USE_THE_ABILITY, &[]);
        return;
    }
    if !is_awakened(world, oid) {
        send_sm_to_player(world, oid, sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN, &[]);
        return;
    }
    send_to_player(world, oid, server_packets::ex_ap_list_wnd(open));
    send_ap_skill_list(world, oid);
}

/// What a `RequestAcquireAbilityList` asks for.
enum LearnList {
    /// `(id, level)` of each skill.
    Skills(Vec<(i32, i32)>),
    /// Java's `_skills = null`: a level under 1 or a skill sent twice.
    Malformed,
}

/// `RequestAcquireAbilityList.readImpl`: three trees of `(id, level)`. `None`
/// is a body too short, dropped before `runImpl`.
fn read_learn_list(body: &[u8]) -> Option<LearnList> {
    let mut r = PacketReader::new(body);
    r.read_i32()?; // total size
    let mut skills: Vec<(i32, i32)> = Vec::new();
    for _ in 0..TREE_SIZE {
        let size = r.read_i32()?;
        for _ in 0..size {
            let (id, level) = (r.read_i32()?, r.read_i32()?);
            if level < 1 || skills.iter().any(|&(known, _)| known == id) {
                return Some(LearnList::Malformed);
            }
            skills.push((id, level));
        }
    }
    Some(LearnList::Skills(skills))
}

/// Mark the client's player as busy with a learn or a reset; `None` when it is
/// already. [`refuse`] ends it.
fn begin_request(world: &mut World, client_id: u32) -> Option<i32> {
    let oid = world.player_oid(client_id)?;
    if world.has::<AbilityLearnRequest>(oid) {
        return None;
    }
    world.objects.add_components(&oid, AbilityLearnRequest);
    Some(oid)
}

fn refuse(world: &mut World, oid: i32, failed: bool) {
    if failed {
        send_to_player(world, oid, server_packets::action_failed());
    }
    world.objects.remove_component::<AbilityLearnRequest>(&oid);
}

/// The olympiad and event gates the learn and the reset share. `true` when
/// one refused.
fn olympiad_or_event(world: &mut World, oid: i32) -> bool {
    if crate::game_loop::olympiad::matches::in_match(world, oid) {
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_CANNOT_USE_OR_RESET_ABILITY_POINTS_WHILE_PARTICIPATING_IN_THE_OLYMPIAD_OR_CEREMONY_OF_CHAOS,
            &[],
        );
        return true;
    }
    if player(world, oid).is_some_and(|p| p.on_event) {
        if let Some(client_id) = helpers::client_for_player(world, oid) {
            helpers::send_message(
                world,
                client_id,
                "You cannot use or reset Ability Points while participating in an event.",
            );
        }
        return true;
    }
    false
}

/// `RequestAcquireAbilityList`.
pub(crate) fn handle_request_acquire_ability_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(parsed) = read_learn_list(body) else {
        return;
    };
    let Some(oid) = begin_request(world, client_id) else {
        return;
    };
    let LearnList::Skills(requested) = parsed else {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "ability",
            &format!("Player {oid} tried to exploit RequestAcquireAbilityList!"),
        );
        return refuse(world, oid, false);
    };
    if on_plain_subclass(world, oid) {
        return refuse(world, oid, false);
    }
    let Some(level) = player(world, oid).map(|p| p.level) else {
        return refuse(world, oid, false);
    };
    let points = ability_points(level);
    if points <= 0 || points == ability_points_used(world, oid) {
        tracing::warn!("{oid} is trying to learn ability without ability points!");
        return refuse(world, oid, false);
    }
    if level < ABILITY_MIN_LEVEL {
        send_sm_to_player(world, oid, sm_ids::REACH_LEVEL_85_TO_USE_THE_ABILITY, &[]);
        return refuse(world, oid, false);
    }
    if !is_awakened(world, oid) {
        send_sm_to_player(world, oid, sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN, &[]);
        return refuse(world, oid, false);
    }
    if olympiad_or_event(world, oid) {
        return refuse(world, oid, false);
    }

    let mut spent = [0; TREE_SIZE];
    let mut to_learn = Vec::with_capacity(requested.len());
    for &(id, level) in &requested {
        let Some(learn) = world.data.skill_trees.ability_skill(id, level).cloned() else {
            tracing::warn!("SkillLearn {id} ({level}) not found!");
            return refuse(world, oid, true);
        };
        if world.data.skill_data.get(id, level).is_none() {
            tracing::warn!("Skill {id} ({level}) not found!");
            return refuse(world, oid, true);
        }
        // Java adds the *requested* level for a skill already known.
        if skill_level(world, oid, id) > 0 {
            spent[(learn.tree_id - 1).to_usize()] += level;
        }
        to_learn.push(learn);
    }
    // Tree, then row, then column (Java reads the column from `row`; J,
    // fixed in `skill_tree::new_learn`).
    to_learn.sort_by_key(|l| (l.tree_id, l.row, l.column));

    for learn in to_learn {
        let tree = (learn.tree_id - 1).to_usize();
        let known_level = skill_level(world, oid, learn.skill_id);
        let cost = learn.skill_level - known_level;
        if learn.points_required > spent[tree] {
            tracing::warn!(
                "{oid} is trying to learn {} without enough ability points spent!",
                learn.skill_id
            );
            return refuse(world, oid, true);
        }
        if learn
            .pre_req_skills
            .iter()
            .any(|&(id, level)| skill_level(world, oid, id) < level)
        {
            tracing::warn!(
                "{oid} is trying to learn {} without having prerequsite skill!",
                learn.skill_id
            );
            return refuse(world, oid, true);
        }
        if ability_points(level) - ability_points_used(world, oid) < cost {
            tracing::warn!("{oid} is trying to learn ability without ability points!");
            return refuse(world, oid, true);
        }
        spent[tree] += cost;
        // `addSkill(skill, true)`.
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) {
            book.0.insert(learn.skill_id, learn.skill_level);
        }
        subclass::note_learned_skill(world, oid, learn.skill_id, learn.skill_level);
        let used = ability_points_used(world, oid);
        set_ability_points_used(world, oid, used + cost);
    }

    send_ap_skill_list(world, oid);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(FOLLOW_UP_MS),
        ScheduledTask::AbilityLearnDone {
            object_id: oid,
            reset: false,
        },
    );
}

/// `RequestResetAbilityPoint`.
pub(crate) fn handle_request_reset_ability_point(world: &mut World, client_id: u32) {
    let Some(oid) = begin_request(world, client_id) else {
        return;
    };
    if on_plain_subclass(world, oid) {
        return refuse(world, oid, false);
    }
    let Some((level, sp, store_type)) = player(world, oid).map(|p| (p.level, p.sp, p.store_type))
    else {
        return refuse(world, oid, false);
    };
    // `isInStoreMode() || getActiveRequester() != null`.
    let requester = crate::game_loop::character::requests::active_requester(world, oid).is_some();
    if store_type != 0 || requester {
        return refuse(world, oid, false);
    }
    if level < ABILITY_MIN_LEVEL {
        send_sm_to_player(world, oid, sm_ids::REACH_LEVEL_85_TO_USE_THE_ABILITY, &[]);
        return refuse(world, oid, false);
    }
    if olympiad_or_event(world, oid) {
        return refuse(world, oid, false);
    }
    let text = if ability_points(level) == 0 {
        Some("You don't have ability points to reset!")
    } else if ability_points_used(world, oid) == 0 {
        Some("You haven't used your ability points yet!")
    } else {
        None
    };
    if let Some(text) = text {
        if let Some(client_id) = helpers::client_for_player(world, oid) {
            helpers::send_message(world, client_id, text);
        }
        return refuse(world, oid, false);
    }
    let cost = world.cfg.character.ability_points_reset_sp;
    if sp < cost {
        send_sm_to_player(world, oid, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_FOR_THIS, &[]);
        return refuse(world, oid, false);
    }

    if let Some(p) = world.objects.get_component_mut::<data::model::Player>(&oid) {
        p.sp -= cost;
    }
    remove_ability_skills(world, oid);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(FOLLOW_UP_MS),
        ScheduledTask::AbilityLearnDone {
            object_id: oid,
            reset: true,
        },
    );
}

/// The 300 ms follow-up of a learn (`reset == false`) or a reset.
pub(crate) fn ability_learn_done(world: &mut World, oid: i32, reset: bool) {
    if world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_none()
    {
        return;
    }
    if reset {
        set_ability_points_used(world, oid, 0);
        send_ap_skill_list(world, oid);
    } else {
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
        crate::game_loop::admin::refresh_skill_list(world, oid);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    world.objects.remove_component::<AbilityLearnRequest>(&oid);
}
