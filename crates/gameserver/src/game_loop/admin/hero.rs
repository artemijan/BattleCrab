//! `AdminAdmin`'s hero commands — the Game panel's "Set Hero" / "Give unclaimed
//! Hero" buttons. `//sethero` toggles hero status on the target (grant/remove
//! the hero skill tree + refresh the aura). `//givehero` is the Olympiad claim
//! path: with no unclaimed-hero list (Olympiad crowning is unported, G25) the
//! target can never claim — Java's own outcome on a server with no crowned hero.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Target = the current target if it's a player, else the GM (Java falls back to
/// `activeChar`). `None` only when nothing is targeted at all (Java's
/// `getTarget() == null` → INVALID_TARGET).
fn hero_target(world: &World, gm_object_id: i32) -> Option<i32> {
    let target = target::current(world, gm_object_id)?;
    Some(if world.objects.has_component::<Player>(&target) {
        target
    } else {
        gm_object_id
    })
}

/// `//sethero` — toggle the target's hero status.
pub(super) fn admin_sethero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let now = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_hero);
    set_hero(world, target, !now);
}

/// `//settruehero` — toggle the target's `isTrueHero()` flag (Java
/// `AdminAdmin`: `target.setTrueHero(!target.isTrueHero()); broadcastUserInfo()`).
/// This is a *different* flag from `//sethero`: it grants no skills and does
/// not touch the hero glow byte — it drives its own `100 : 0` byte at the tail
/// of `CharInfo`/`UserInfo`. Transient, exactly as in Java.
pub(super) fn admin_settruehero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component_mut::<Player>(&target) else {
        return;
    };
    // Java answers nothing; the glow byte is the reply.
    p.true_hero = !p.true_hero;
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `//givehero` (confirmDlg) — the Olympiad hero-claim path.
pub(super) fn admin_givehero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    // Java: `Hero.isHero(objectId)` → already claimed.
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_hero)
    {
        send_message(
            world,
            client_id,
            "This player has already claimed the hero status.",
        );
        return;
    }
    // Java: `!Hero.isUnclaimedHero(objectId)` → cannot claim. Anyone off the
    // current Olympiad crown lands here.
    if !world.olympiad.is_unclaimed_hero(target) {
        send_message(
            world,
            client_id,
            "This player cannot claim the hero status.",
        );
        return;
    }
    crate::game_loop::olympiad::claim_hero(world, target);
}

/// The ids of `skills` the target's book holds — what `removeSkill` finds to
/// take (it returns early on a skill not known).
fn known_ids(world: &World, target: i32, skills: &[(i32, i32)]) -> Vec<i32> {
    world
        .objects
        .get_component::<SkillBook>(&target)
        .map(|b| {
            skills
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| b.0.contains_key(id))
                .collect()
        })
        .unwrap_or_default()
}

/// Java `Player.setHero`: grant the hero skill tree when turning hero on while
/// on the base class (removed in every other case), set the flag, refresh the
/// hero aura, and resend the skill list + UserInfo.
pub(crate) fn set_hero(world: &mut World, target: i32, hero: bool) {
    let on_base = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.base_class_id == p.class_id);
    let hero_skills: Vec<(i32, i32)> = world.data.skill_trees.hero_skills().to_vec();
    if hero && on_base {
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
            for (id, level) in &hero_skills {
                book.0.insert(*id, *level);
            }
        }
    } else {
        // `removeSkill(skill, false, true)`: `cancelEffect` stops the effects
        // of a skill that was known, so a running hero buff ends with it.
        let known = known_ids(world, target, &hero_skills);
        for id in known {
            crate::game_loop::skills::remove_player_skill(world, target, id);
        }
    }
    // Hero glow = isHero || (isGM && GM_HERO_AURA).
    let gm_aura = world.data.gm.hero_aura;
    let is_gm = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_gm(&world.data));
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_hero = hero;
        p.hero_aura = hero || (is_gm && gm_aura);
    }
    super::skills::refresh_skill_list(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

/// `AdminEditChar`'s `//setnoble` — the targeted player, else the GM himself
/// (Java never answers `INVALID_TARGET` here), cycles through the three noble
/// levels: none → Noble → Exalted → none, each with its own line to the player.
pub(super) fn admin_setnoble(world: &mut World, client_id: u32, gm_object_id: i32) {
    let target = super::target_player(world, gm_object_id);
    let Some((noble, exalted)) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| (p.is_noble, p.is_exalted))
    else {
        return;
    };
    let msg = match (noble, exalted) {
        (true, true) => {
            set_noble(world, target, false);
            "A GM removed your nobless status!"
        }
        (true, false) => {
            if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
                p.is_exalted = true;
            }
            crate::game_loop::character::player_info::broadcast_user_info(world, target);
            "A GM changed your nobless status to exalted!"
        }
        _ => {
            set_noble(world, target, true);
            "A GM added you nobless status!"
        }
    };
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, target) {
        send_message(world, cid, msg);
    }
    if target != gm_object_id {
        let name = crate::game_loop::helpers::player_name_or_empty(world, target);
        send_message(
            world,
            client_id,
            &format!("You've changed nobless status of: {name}"),
        );
    }
}

/// Java `Player.setNobleLevel`: grant the noble tree's `autoGet` rows when
/// turning nobless on (`getNobleSkillAutoGetTree`), remove the whole tree
/// otherwise, set the flag, and resend the skill list + UserInfo.
///
/// The tree's other rows are the Exalted skills (`learnedByFS`), which are
/// learned one by one and never granted here. The data layer keeps the tree
/// as flat `(id, level)` pairs without the `autoGet` flag; those rows are
/// exactly `Player.DUAL_CLASS_SKILLS`, so that list tells them apart.
///
/// Unlike `setHero`, Java does **not** gate this on being on the base class —
/// nobless is a property of the character, not of the active class, so a
/// subclass keeps it.
pub(crate) fn set_noble(world: &mut World, target: i32, noble: bool) {
    let noble_skills: Vec<(i32, i32)> = world.data.skill_trees.noble_skills().to_vec();
    if noble {
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
            for (id, level) in &noble_skills {
                if crate::game_loop::character::subclass::DUAL_CLASS_SKILLS.contains(id) {
                    continue;
                }
                book.0.insert(*id, *level);
            }
        }
    } else {
        // `removeSkill(skill, false, true)`: `cancelEffect` stops what a known
        // skill landed, so a running Noblesse Blessing or song on the player
        // ends with the status, as `set_hero` already does. Round 13: the port
        // only dropped the book entries.
        let known = known_ids(world, target, &noble_skills);
        for id in known {
            crate::game_loop::skills::remove_player_skill(world, target, id);
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_noble = noble;
        p.is_exalted &= noble;
    }
    super::skills::refresh_skill_list(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}
