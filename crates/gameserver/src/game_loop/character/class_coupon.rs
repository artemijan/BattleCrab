//! The class-change coupon: the `ClassChangeCoupon` item handler that opens
//! the window, and `ExClassChange` (0x2CB), which the `PlayerClassChange`
//! script answers by rebuilding the character as the chosen class and sending
//! the client back to character select.
//!
//! "High-grade" skills are the ones a coupon change can extract into reward
//! coupons and keep a history of. For a Cardinal they are the Tranquility and
//! Eventide skills named in `config.xml`; for every other class it is the
//! highest-level tree skill learned with a 4-star enchant book.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::{
    CLASS_CHANGE_COUPON_ACTIVE, CLASS_CHANGE_COUPON_ITEM_ID, CLASS_CHANGE_HISTORY, PlayerVariables,
};
use crate::model::components::skills::SkillBook;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `PlayerClass.CARDINAL`.
const CARDINAL: i32 = 97;

/// A skill as the history strings carry it: `(id, level, sub-level)`.
type SkillRef = (i32, i32, i32);

fn vars(world: &World, oid: i32) -> Option<&PlayerVariables> {
    world.objects.get_component::<PlayerVariables>(&oid)
}

fn vars_mut(world: &mut World, oid: i32) -> Option<&mut PlayerVariables> {
    world.objects.get_component_mut::<PlayerVariables>(&oid)
}

fn send_fail(world: &World, oid: i32) {
    helpers::send_to_player(world, oid, server_packets::ex_class_change_fail());
}

/// `ClassChangeManager.canCheckAction`: peace zone, out of combat, not
/// transformed, alive, not immobilised, no private store. Each refusal sends
/// its own line.
fn can_check_action(world: &World, oid: i32) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return false;
    };
    let refusal = if !crate::game_loop::mail::in_peace_zone(world, oid) {
        Some(sm_ids::YOU_CAN_CHANGE_THE_CLASS_ONLY_IN_A_PEACEFUL_ZONE)
    } else if crate::game_loop::client::user_commands::in_combat(world, oid) {
        Some(sm_ids::NOT_AVAILABLE_IN_COMBAT)
    } else if p.transform_id != 0 {
        Some(sm_ids::YOU_CANNOT_CHANGE_CLASSES_WHILE_YOU_ARE_TRANSFORMED)
    } else if helpers::is_dead(world, oid) {
        Some(sm_ids::YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_DEAD)
    } else if world
        .objects
        .has_component::<crate::model::components::combat::Immobilized>(&oid)
    {
        Some(sm_ids::YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_IMMOBILIZED_PETRIFIED_PARALIZED_ETC)
    } else if p.store_type != 0 {
        Some(sm_ids::YOU_CANNOT_PERFORM_THIS_ACTION_WHILE_USING_PRIVATE_WORKSHOP_OR_PRIVATE_STORE)
    } else {
        None
    };
    match refusal {
        Some(id) => {
            helpers::send_sm_bare_to_player(world, oid, id);
            false
        }
        None => true,
    }
}

fn known_level(world: &World, oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&oid)
        .and_then(|b| b.0.get(&skill_id).copied())
}

/// `ClassChangeManager.getCurrentHighGradeSkills`. A Cardinal with Eventide
/// lists Tranquility (Master) then Eventide; without it, base Tranquility.
/// Any other class lists its highest-level known skill whose tree entry
/// needs a 4-star book; on a level tie the lowest skill id wins, where Java
/// keeps the first in its skill map's hash order.
fn current_high_grade_skills(world: &World, oid: i32) -> Vec<SkillRef> {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return Vec::new();
    };
    if class_id != CARDINAL {
        return four_star_book_skill(world, oid, class_id)
            .into_iter()
            .collect();
    }
    let cfg = &world.data.class_change;
    let mut out = Vec::new();
    let eventide = cfg.skill_id("eventideMasterSkill");
    if let Some(level) = known_level(world, oid, eventide) {
        let master = cfg.skill_id("tranquilityMasterSkill");
        if let Some(master_level) = known_level(world, oid, master) {
            out.push((master, master_level, 0));
        }
        out.push((eventide, level, 0));
    } else {
        let base = cfg.skill_id("tranquilityBaseSkill");
        if let Some(level) = known_level(world, oid, base) {
            out.push((base, level, 0));
        }
    }
    out
}

/// The non-Cardinal half of `getCurrentHighGradeSkills`.
fn four_star_book_skill(world: &World, oid: i32, class_id: i32) -> Option<SkillRef> {
    let book = world.objects.get_component::<SkillBook>(&oid)?;
    let mut known: Vec<(i32, i32)> = book.0.iter().map(|(&id, &lvl)| (id, lvl)).collect();
    known.sort_unstable();
    let mut selected: Option<(i32, i32)> = None;
    for (skill_id, level) in known {
        let learn = world
            .data
            .skill_trees
            .best_matching_learn(class_id, skill_id, level);
        if learn.is_some_and(|l| has_required_book_for_star(world, l, 4))
            && selected.is_none_or(|(_, best)| level > best)
        {
            selected = Some((skill_id, level));
        }
    }
    let (skill_id, level) = selected?;
    let sub = world
        .objects
        .get_component::<crate::model::components::skills::SkillEnchants>(&oid)
        .and_then(|e| e.0.get(&skill_id).copied())
        .unwrap_or(0);
    Some((skill_id, level, sub))
}

/// `ClassChangeManager.hasRequiredBookForStar`: one of the entry's required
/// items is a `star`-level enchant item worth 300000 exp or more.
fn has_required_book_for_star(
    world: &World,
    learn: &crate::data::skill_tree::SkillLearn,
    star: i32,
) -> bool {
    let Some(items) = world.data.skill_enchant.enchant_items(star) else {
        return false;
    };
    learn.required_items.iter().flatten().any(|(id, _)| {
        items
            .get(id)
            .is_some_and(|i| i.star_level == star && i.exp >= 300_000)
    })
}

/// `ClassChangeManager.getExtractionRewardId`: a Cardinal's Eventide pays the
/// legendary coupon and its Tranquility the heroic one; for every other
/// class, a level 2+ skill pays the pack and level 1 the heroic coupon.
fn extraction_reward_id(world: &World, class_id: i32, (skill_id, level, _): SkillRef) -> i32 {
    let cfg = &world.data.class_change;
    if class_id == CARDINAL {
        if skill_id == cfg.skill_id("eventideMasterSkill") {
            cfg.coupon_id("legendaryCoupon")
        } else {
            cfg.coupon_id("heroicCoupon")
        }
    } else if level >= 2 {
        cfg.coupon_id("packCoupon")
    } else {
        cfg.coupon_id("heroicCoupon")
    }
}

/// A history string back into skills, keeping only the entries the skill
/// table knows (Java's `SkillData.getSkill(...) != null`).
fn parse_history(world: &World, data: &str) -> Vec<SkillRef> {
    data.split('|')
        .filter_map(|s| {
            let p: Vec<i32> = s.split(',').filter_map(|v| v.parse().ok()).collect();
            (p.len() >= 3).then(|| (p[0], p[1], p[2]))
        })
        .filter(|&(id, level, _)| world.data.skill_data.get(id, level).is_some())
        .collect()
}

fn format_history(skills: &[SkillRef]) -> String {
    skills
        .iter()
        .map(|(id, level, sub)| format!("{id},{level},{sub}"))
        .collect::<Vec<_>>()
        .join("|")
}

/// The extraction cost tier one class's high-grade skills reach: 2 if any is
/// level 2 or above, else 1 if there are any.
fn extract_tier(skills: &[SkillRef]) -> u8 {
    if skills.iter().any(|&(_, level, _)| level >= 2) {
        2
    } else if skills.is_empty() {
        0
    } else {
        1
    }
}

/// `handlers/items/ClassChangeCoupon.onItemUse`: arm the coupon and open the
/// window with the character's class history.
///
/// Java walks the variable map in its hash order; the history here is listed
/// by class id, with the current class last as Java appends it.
pub(crate) fn use_coupon(world: &mut World, oid: i32, item_id: i32) -> bool {
    if !can_check_action(world, oid) {
        send_fail(world, oid);
        return false;
    }
    let Some(current) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return false;
    };

    let mut history: Vec<(i32, Vec<SkillRef>)> = vars(world, oid)
        .map(|v| {
            v.0.iter()
                .filter_map(|(key, data)| {
                    let class_id = key.strip_prefix(CLASS_CHANGE_HISTORY)?.parse().ok()?;
                    Some((class_id, parse_history(world, data)))
                })
                .collect()
        })
        .unwrap_or_default();
    history.sort_by_key(|&(class_id, _)| class_id);
    let mut prev_classes: Vec<i32> = history.iter().map(|&(class_id, _)| class_id).collect();
    if !prev_classes.contains(&current) {
        prev_classes.push(current);
    }

    let current_skills = current_high_grade_skills(world, oid);
    // `highGradeSkillHistory.put(currentClassId, …)`: replaces a stored entry
    // for the current class in place, or appends one.
    match history
        .iter_mut()
        .find(|(class_id, _)| *class_id == current)
    {
        Some(entry) => entry.1 = current_skills.clone(),
        None => history.push((current, current_skills.clone())),
    }

    let past = || history.iter().filter(|(class_id, _)| *class_id != current);
    let change_class_type = if past().any(|(_, skills)| !skills.is_empty()) {
        2
    } else {
        1
    };
    let mut extract_type = past()
        .map(|(_, skills)| extract_tier(skills))
        .max()
        .unwrap_or(0);
    if extract_type == 0 {
        extract_type = extract_tier(&current_skills);
    }

    if let Some(v) = vars_mut(world, oid) {
        v.set(CLASS_CHANGE_COUPON_ACTIVE, true);
        v.set(CLASS_CHANGE_COUPON_ITEM_ID, item_id);
    }
    helpers::send_to_player(
        world,
        oid,
        server_packets::ex_class_change_ui_open(
            &prev_classes,
            change_class_type,
            &history,
            extract_type,
        ),
    );
    true
}

/// `ExClassChange` (0x2CB), as `PlayerClassChange.onClassChangeRequest`
/// answers it.
pub(crate) fn handle_ex_class_change(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (
        Some(class_id),
        Some(_race_id),
        Some(sex),
        Some(_job_group),
        Some(extract),
        Some(commission),
    ) = (
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
        r.read_u8(),
        r.read_i32(),
    )
    else {
        return;
    };
    let extract = extract != 0;
    let Some(oid) = helpers::player_of(world, client_id) else {
        return;
    };

    let armed = vars(world, oid).is_some_and(|v| v.get_bool(CLASS_CHANGE_COUPON_ACTIVE, false));
    if !armed || !crate::game_loop::mail::in_peace_zone(world, oid) {
        send_fail(world, oid);
        return;
    }
    if world.data.player_templates.get(class_id).is_none() {
        send_fail(world, oid);
        return;
    }
    let coupon_id = vars(world, oid).map_or(-1, |v| v.get_int(CLASS_CHANGE_COUPON_ITEM_ID, -1));
    let held = coupon_id > 0
        && world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&oid)
            .is_some_and(|inv| inv.first_of_item(coupon_id).is_some());
    if !held {
        send_fail(world, oid);
        return;
    }

    let origin_has_skills = !current_high_grade_skills(world, oid).is_empty();
    let dest_has_history = vars(world, oid)
        .and_then(|v| v.get_str(&format!("{CLASS_CHANGE_HISTORY}{class_id}")))
        .is_some_and(|data| !data.is_empty());
    match (origin_has_skills, dest_has_history) {
        // The origin's skills, with no history waiting at the destination:
        // extract them now, or keep them in the origin's history.
        (true, false) => {
            if extract {
                extract_from_player(world, client_id, oid, commission);
            } else {
                save_class_history(world, oid);
            }
        }
        // Nothing to carry, but the destination left skills behind: extract
        // those, or leave the history for another time.
        (false, true) => {
            if extract {
                extract_from_history(world, client_id, oid, commission, class_id);
            }
        }
        // Both: the origin always goes into history; the destination's may be
        // extracted.
        (true, true) => {
            save_class_history(world, oid);
            if extract {
                extract_from_history(world, client_id, oid, commission, class_id);
            }
        }
        (false, false) => {}
    }

    wipe_player(world, oid);
    apply_class(world, oid, class_id, sex);
    learn_skills(world, oid, class_id);
    finalize_change(world, client_id, oid, coupon_id);
    crate::game_loop::net::restart_to_character_select(world, client_id);
}

/// `destroyItemByItemId(FEE, commissionId, 1, …, true)`.
fn pay_commission(world: &mut World, client_id: u32, oid: i32, commission: i32) -> bool {
    inventory::destroy_item_by_item_id(world, client_id, oid, commission, 1, true)
}

/// `addItem(REWARD, rewardId, 1, …, true)`.
fn give_reward(world: &mut World, client_id: u32, oid: i32, item_id: i32) {
    if let Some(changes) = inventory::add_inventory_item_changes(world, oid, item_id, 1) {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::obtained_item_sm(item_id, 1),
        );
        inventory::send_inventory_update(world, oid, changes);
    }
}

/// `handleExtractionFromPlayer`: pay the commission, then turn each current
/// high-grade skill into its reward coupon and forget it.
fn extract_from_player(world: &mut World, client_id: u32, oid: i32, commission: i32) {
    if commission <= 0 {
        return;
    }
    let skills = current_high_grade_skills(world, oid);
    if skills.is_empty() || !pay_commission(world, client_id, oid, commission) {
        return;
    }
    let class_id = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.class_id);
    for skill in skills {
        let reward = extraction_reward_id(world, class_id, skill);
        if reward > 0 {
            give_reward(world, client_id, oid, reward);
            crate::game_loop::skills::remove_player_skill(world, oid, skill.0);
            crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, skill.0);
        }
    }
}

/// `handleExtractionFromHistory`: pay the commission, pay out the
/// destination's stored skills, and clear its history entry. A Cardinal is
/// paid per skill; any other class once, for its highest-level entry (the
/// level-2 pack already holds both coupons).
fn extract_from_history(
    world: &mut World,
    client_id: u32,
    oid: i32,
    commission: i32,
    dest_class: i32,
) {
    if commission <= 0 {
        return;
    }
    let key = format!("{CLASS_CHANGE_HISTORY}{dest_class}");
    let Some(data) = vars(world, oid)
        .and_then(|v| v.get_str(&key))
        .map(str::to_string)
    else {
        return;
    };
    let skills = parse_history(world, &data);
    if skills.is_empty() || !pay_commission(world, client_id, oid, commission) {
        return;
    }
    if dest_class == CARDINAL {
        for &skill in &skills {
            let reward = extraction_reward_id(world, dest_class, skill);
            if reward > 0 {
                give_reward(world, client_id, oid, reward);
            }
        }
    } else {
        // The first highest-level entry, as Java's strict `>` keeps it.
        let mut best = skills[0];
        for &s in &skills {
            if s.1 > best.1 {
                best = s;
            }
        }
        let reward = extraction_reward_id(world, dest_class, best);
        if reward > 0 {
            give_reward(world, client_id, oid, reward);
        }
    }
    if let Some(v) = vars_mut(world, oid) {
        v.remove(&key);
    }
}

/// `saveClassHistory`: the current class's high-grade skills into its
/// history entry, empty when it has none. A Cardinal stores exactly what it
/// knows; any other class stores its skill's level 1, plus level 2 if it had
/// reached it.
fn save_class_history(world: &mut World, oid: i32) {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return;
    };
    let skills = current_high_grade_skills(world, oid);
    let stored: Vec<SkillRef> = if class_id == CARDINAL || skills.is_empty() {
        skills
    } else {
        let (id, level, _) = skills[0];
        [1, 2]
            .into_iter()
            .filter(|&l| l == 1 || level >= 2)
            .filter(|&l| world.data.skill_data.get(id, l).is_some())
            .map(|l| (id, l, 0))
            .collect()
    };
    if let Some(v) = vars_mut(world, oid) {
        v.set(
            &format!("{CLASS_CHANGE_HISTORY}{class_id}"),
            format_history(&stored),
        );
    }
}

/// `wipePlayer`: both hands and anything the current class cannot use come
/// off, every skill is forgotten, and every skill shortcut goes.
fn wipe_player(world: &mut World, oid: i32) {
    crate::game_loop::items::disarm_hands(world, oid);
    super::class_change::disarm_unusable_equipment(world, oid);
    let skills: Vec<i32> = world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| b.0.keys().copied().collect())
        .unwrap_or_default();
    for skill_id in skills {
        crate::game_loop::skills::remove_player_skill(world, oid, skill_id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, skill_id);
    }
    // `getAllSkills()` also holds the clan and residence skills.
    crate::game_loop::clans::clan_skills::remove_clan_skills_from_member(world, oid);
    crate::game_loop::client::shortcuts::remove_all_skill_shortcuts(world, oid);
}

/// `applyClass`: `setPlayerClass` + `setBaseClass`, the sex the window
/// picked, then the store. The race follows the new class's template, which
/// Java reads off the template and this port keeps on the `Player`.
pub(crate) fn apply_class(world: &mut World, oid: i32, class_id: i32, sex: i32) {
    crate::game_loop::character::subclass::set_class_id(world, oid, class_id);
    let race = world
        .data
        .player_templates
        .get(class_id)
        .and_then(|t| t.race())
        .map(|r| r as i32);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.base_class_id = class_id;
        p.is_female = sex == 1;
        if let Some(race) = race {
            p.race = race;
        }
    }
    crate::game_loop::net::store_player_now(world, oid);
}

/// `learnSkills`: `giveAvailableSkills(false, true, true)` (every tree skill
/// the level reaches, book skills included, no Forgotten Scroll ones), then
/// a Cardinal loses its Tranquility and Eventide skills. Any other class
/// loses every skill its complete tree teaches with a 4-star book.
fn learn_skills(world: &mut World, oid: i32, class_id: i32) {
    let Some(level) = world.objects.get_component::<Player>(&oid).map(|p| p.level) else {
        return;
    };
    let known = world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let granted = world
        .data
        .skill_trees
        .all_available_skills(class_id, level, &known, true, false);
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) {
        for (id, level) in granted {
            book.0.insert(id, level);
        }
    }
    let removed: Vec<i32> = if class_id == CARDINAL {
        let cfg = &world.data.class_change;
        vec![
            cfg.skill_id("tranquilityBaseSkill"),
            cfg.skill_id("tranquilityMasterSkill"),
            cfg.skill_id("eventideMasterSkill"),
        ]
    } else {
        world
            .data
            .skill_trees
            .complete_entries(class_id)
            .into_iter()
            .filter(|l| has_required_book_for_star(world, l, 4))
            .map(|l| l.skill_id)
            .collect()
    };
    for skill_id in removed {
        if known_level(world, oid, skill_id).is_some() {
            crate::game_loop::skills::remove_player_skill(world, oid, skill_id);
            crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, skill_id);
        }
    }
}

/// `finalizeChange`: the coupon is spent, the window disarmed, the stats
/// recomputed, and the client told the change is done.
fn finalize_change(world: &mut World, client_id: u32, oid: i32, coupon_id: i32) {
    // `destroyItem(FEE, coupon, 1, …, true)`; the coupon stacks, so the
    // instance is the item id's one stack.
    inventory::destroy_item_by_item_id(world, client_id, oid, coupon_id, 1, true);
    if let Some(v) = vars_mut(world, oid) {
        v.remove(CLASS_CHANGE_COUPON_ACTIVE);
        v.remove(CLASS_CHANGE_COUPON_ITEM_ID);
    }
    helpers::recalculate_player_stats_and_vitals(world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    if let Some(list) = helpers::skill_list_packet(world, oid, 0) {
        helpers::send_to_player(world, oid, list);
    }
    helpers::send_to_player(
        world,
        oid,
        server_packets::ex_acquire_skill_result(
            0,
            0,
            true,
            sm_ids::CONGRATULATIONS_YOU_VE_COMPLETED_THE_CLASS_CHANGE,
        ),
    );
}
