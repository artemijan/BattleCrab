//! Auto use — port of `taskmanager/AutoUseTaskManager` and the `.playskills` /
//! `.playitems` / `.playpotion` pages, the second half of auto play
//! (`PLAN_G33_AUTO_PLAY.md`).
//!
//! Four loops share one 300 ms pass, in Java's order: **supply items**, the
//! **healing potion**, **buffs**, then **attack skills**. Each is
//! independently config-gated (`EnableAutoItem` / `EnableAutoPotion` /
//! `EnableAutoSkill`). The first three stop inside a peace zone (Java's
//! "fixes start area issue" for buffs); attack skills need a target outside
//! one, and only run while auto play itself is on.
//!
//! **A configured entry that the player no longer has is dropped from the
//! list**, not merely skipped: Java removes the id the moment the item is gone
//! or the skill unknown, so the panel self-cleans rather than accumulating
//! dead entries.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::hp_pair;
use crate::game_loop::helpers::is_alike_dead;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::is_playable;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::skills::item_skills;
use crate::model::Player;
use crate::model::components::player::{AutoPlaySettings, AutoUseSettings};
use crate::model::components::skills::SkillBook;
use crate::model::inventory::Inventory;
use crate::model::skill::Skill;
use crate::model::skill::target::{AffectScope, TargetType};
use crate::world::World;

use crate::game_loop::helpers::client_for_player;

/// Java `REUSE_MARGIN_TIME`: a buff with this many seconds (or fewer) left is
/// recast.
const REUSE_MARGIN_SECS: u64 = 3;

/// Java's pool runs every 300 ms (`TASK_DELAY`).
pub(crate) fn tick_period() -> u64 {
    crate::scheduler::ms_to_ticks(300u64)
}

/// `AutoUseTaskManager.AutoUse.run` — one pass over every active player.
pub(crate) fn tick(world: &mut World) {
    let active: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            crate::game_loop::automation::play::settings(world, *oid)
                .is_some_and(|s: AutoPlaySettings| s.active)
        })
        .collect();
    for player_oid in active {
        run_for_player(world, player_oid);
    }
}

fn run_for_player(world: &mut World, player_oid: i32) {
    // `isSitting() || hasBlockActions() || isControlBlocked() || isAlikeDead()
    // || isMounted() || (isTransformed() && isRiding())`.
    let blocked = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.sitting || p.is_mounted())
        || is_alike_dead(world, player_oid)
        || crate::game_loop::abnormal::is_blocked_from_actions(world, player_oid)
        || crate::game_loop::abnormal::is_control_blocked(world, player_oid);
    if blocked {
        return;
    }
    // `isInsideZone(ZoneId.PEACE) || isInsideZone(ZoneId.SAYUNE)`.
    let in_peace = crate::game_loop::space::zones::has_zone_flag(
        world,
        player_oid,
        crate::data::zone_data::ZoneKind::Peace,
    ) || crate::game_loop::space::sayune::in_sayune_zone(world, player_oid);

    if world.cfg.auto_play.item && !in_peace {
        use_supply_items(world, player_oid);
    }
    if world.cfg.auto_play.potion && !in_peace {
        use_potion(world, player_oid);
    }
    if world.cfg.auto_play.skill {
        if !in_peace {
            cast_buffs(world, player_oid);
        }
        if crate::game_loop::automation::play::is_auto_playing(world, player_oid) {
            cast_attack_skills(world, player_oid);
        }
    }
}

/// The supply-item loop: use each configured item whose skills are neither up
/// nor on reuse, and pass their conditions. An id the player no longer carries
/// is dropped from the list.
fn use_supply_items(world: &mut World, player_oid: i32) {
    let ids = setting_list(world, player_oid, |s| &s.supply_items);
    'items: for item_id in ids {
        if is_teleporting(world, player_oid) {
            break;
        }
        let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
            forget_item(world, player_oid, item_id);
            continue;
        };
        // `template.checkCondition(player, player, false)`.
        let Some(template) = world.data.item_data.get(item_id) else {
            continue;
        };
        if !crate::game_loop::items::conditions::check_condition(world, player_oid, template, false)
        {
            continue;
        }
        // `isAffectedBySkill || hasSkillReuse || !skill.checkCondition`.
        for (skill_id, level) in item_skills(world, item_id) {
            if crate::game_loop::abnormal::has_buff(world, player_oid, skill_id) {
                continue 'items;
            }
            if let Some(skill) = world.data.skill_data.get(skill_id, level)
                && (crate::game_loop::skills::cast::has_skill_reuse(world, player_oid, skill)
                    || crate::game_loop::skills::conditions::check_cast(
                        world, player_oid, skill, player_oid,
                    )
                    .is_err())
            {
                continue 'items;
            }
        }
        use_reusable(world, player_oid, item_object_id, item_id);
    }
}

/// `AutoUseTaskManager`'s use: skipped silently while the item's own reuse
/// runs, stamped after a successful handler (no group packet, as in Java).
fn use_reusable(world: &mut World, player_oid: i32, item_object_id: i32, item_id: i32) {
    use crate::game_loop::items::item_reuse;
    let reuse = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.reuse_delay);
    if reuse > 0 && item_reuse::remaining_ms(world, player_oid, item_object_id) > 0 {
        return;
    }
    if crate::game_loop::items::use_item_by_object_id(world, player_oid, item_object_id)
        && reuse > 0
    {
        item_reuse::stamp(
            world,
            player_oid,
            item_object_id,
            item_id,
            reuse,
            i64::from(reuse),
        );
    }
}

/// The healing potion: below `AutoPlaySettings.potion_percent` of max HP, drink
/// the one chosen on `.playpotion`. A potion that has run out clears the slot.
fn use_potion(world: &mut World, player_oid: i32) {
    let percent = crate::game_loop::automation::play::settings(world, player_oid)
        .map(|s| s.potion_percent)
        .unwrap_or(0);
    if percent <= 0 {
        return;
    }
    let Some((cur, max)) = hp_pair(world, player_oid) else {
        return;
    };
    if max <= 0.0 || (cur / max) * 100.0 >= percent as f64 {
        return;
    }
    let item_id = world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .map_or(0, |s| s.potion_item);
    if item_id <= 0 {
        return;
    }
    let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
        // `setAutoPotionItem(0)` — the slot empties itself.
        let mut s = settings(world, player_oid);
        s.potion_item = 0;
        store(world, player_oid, s);
        return;
    };
    use_reusable(world, player_oid, item_object_id, item_id);
}

/// The buff loop. A skill the player has forgotten is dropped; one that
/// `can_cast_buff` refuses is skipped. Casting, swinging or teleporting ends
/// the pass, so one cast goes out at a time.
fn cast_buffs(world: &mut World, player_oid: i32) {
    let ids = setting_list(world, player_oid, |s| &s.buffs);
    for skill_id in ids {
        if busy_casting(world, player_oid)
            || is_attacking_now(world, player_oid)
            || is_teleporting(world, player_oid)
        {
            return;
        }
        // `player.getKnownSkill`, else a servitor's then the pet's
        // `getKnownSkill` (their template skills): that summon casts it.
        let found = known_level(world, player_oid, skill_id)
            .map(|level| (player_oid, level))
            .or_else(|| summon_with_skill(world, player_oid, skill_id, false));
        let Some((caster, level)) = found else {
            forget_skill(world, player_oid, skill_id, true);
            continue;
        };
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        let target = crate::game_loop::combat::target::current(world, player_oid);
        // Java asks `canCastBuff(player, …)` whoever casts.
        if !can_cast_buff(world, player_oid, target, &skill) {
            continue;
        }
        // A playable target in good standing (or in the caster's party) gets
        // the buff; otherwise the caster buffs themself, unless already under it.
        let on_target = target.filter(|&t| is_playable(world, t)).is_some_and(|t| {
            let owner = crate::game_loop::servitor::owner_of(world, t).unwrap_or(t);
            let peaceful = world
                .objects
                .get_component::<crate::model::components::combat::PvpState>(&owner)
                .is_none_or(|p| p.flag == 0)
                && world
                    .objects
                    .get_component::<Player>(&owner)
                    .is_some_and(|p| p.reputation >= 0);
            peaceful || same_party(world, owner, player_oid)
        });
        let forced = if on_target {
            None
        } else if target.is_some_and(|t| is_playable(world, t))
            && crate::game_loop::abnormal::has_buff(world, caster, skill_id)
        {
            continue;
        } else {
            Some(caster)
        };
        if caster != player_oid {
            summon_do_cast(world, caster, forced.or(target), &skill);
            continue;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic_on(
                world, cid, player_oid, skill_id, false, false, forced,
            );
        }
    }
}

/// Java `targetPlayer.getParty() == caster.getParty()`. J, fixed: Java's
/// reference compare also holds for two players with no party at all, which
/// would buff a flagged or red stranger; here it needs a shared party.
fn same_party(world: &World, a: i32, b: i32) -> bool {
    let party = |oid| crate::game_loop::party::command_channel::party_id_of(world, oid);
    party(a).is_some_and(|p| party(b) == Some(p))
}

/// Java `canCastBuff`.
fn can_cast_buff(world: &World, player_oid: i32, target: Option<i32>, skill: &Skill) -> bool {
    // Summon check: some servitor must still lack it.
    if skill.affect_scope == AffectScope::SummonExceptMaster
        || skill.target_type == TargetType::Summon
    {
        let servitors = crate::game_loop::servitor::servitors_of(world, player_oid);
        if servitors.is_empty()
            || servitors
                .iter()
                .all(|&s| crate::game_loop::abnormal::has_buff(world, s, skill.id))
        {
            return false;
        }
    }
    if let Some(t) = target
        && is_alike_dead(world, t)
        && !matches!(
            skill.target_type,
            TargetType::Self_ | TargetType::NpcBody | TargetType::PcBody
        )
    {
        return false;
    }
    let playable_target = match target {
        Some(t) if is_playable(world, t) && skill.target_type != TargetType::Self_ => t,
        _ => player_oid,
    };
    if playable_target != player_oid
        && distance_3d(world, player_oid, playable_target)
            .is_none_or(|d| d > f64::from(skill.cast_range))
    {
        return false;
    }
    if !can_use_magic(world, player_oid, playable_target, skill) {
        return false;
    }
    let buffs = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&playable_target);
    let by_skill = buffs.and_then(|b| b.0.iter().find(|a| a.skill_id == skill.id));
    let by_type = buffs.and_then(|b| b.0.iter().find(|a| a.abnormal_type == skill.abnormal_type));
    if let Some(a) = by_type {
        if let Some(b) = by_skill {
            let left_secs = b.expires_at_tick.saturating_sub(world.tick) / 10;
            return a.skill_id == b.skill_id
                && (left_secs <= REUSE_MARGIN_SECS || b.skill_level < skill.level);
        }
        return a.abnormal_level < skill.abnormal_level || a.abnormal_type == "NONE";
    }
    by_skill.is_none()
}

/// Java `canUseMagic`: the item, charge and MP costs can be paid, Spoil is not
/// recast on a spoiled monster, the skill is not on reuse, and its conditions
/// pass.
fn can_use_magic(world: &World, caster: i32, target: i32, skill: &Skill) -> bool {
    // J, fixed: for a servitor caster Java's `playable.getInventory()` is
    // null and an item-consuming skill throws; here a caster with no
    // inventory holds nothing and is refused.
    if skill.item_consume_count > 0
        && world
            .objects
            .get_component::<Inventory>(&caster)
            .map_or(0, |i| i.count_of(skill.item_consume_id))
            < i64::from(skill.item_consume_count)
    {
        return false;
    }
    if world
        .objects
        .get_component::<Player>(&caster)
        .is_some_and(|p| p.charges < skill.charge_consume_count)
    {
        return false;
    }
    let mp = skill.mp_initial_consume + skill.mp_consume;
    if mp > 0
        && world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&caster)
            .is_none_or(|v| v.cur_mp < f64::from(mp))
    {
        return false;
    }
    if skill.id == 254
        && world
            .objects
            .get_component::<crate::model::npc::Npc>(&target)
            .is_some_and(|n| n.spoiler_object_id != 0)
    {
        return false;
    }
    // An attached variant whose stance is up but which is itself on reuse or
    // already on the caster holds the base skill back (the holder's own level,
    // 1, is the one asked about).
    let attach_busy =
        skill.attach_skills.iter().any(|&(required, attached)| {
            crate::game_loop::abnormal::has_buff(world, caster, required)
                && (world.data.skill_data.get(attached, 1).is_some_and(|s| {
                    crate::game_loop::skills::cast::has_skill_reuse(world, caster, s)
                }) || crate::game_loop::abnormal::has_buff(world, caster, attached))
        });
    if attach_busy {
        return false;
    }
    !crate::game_loop::skills::cast::is_skill_disabled(world, caster, skill)
        && crate::game_loop::skills::conditions::check_cast(world, caster, skill, target).is_ok()
}

/// The attack-skill loop: the configured skills are tried in turn from where
/// the last pass left off (Java's `_skillIndex`), at a live, attackable target
/// outside a peace zone; the first one that can be used is cast with ctrl.
fn cast_attack_skills(world: &mut World, player_oid: i32) {
    let count = setting_list(world, player_oid, |s| &s.skills).len();
    for _ in 0..count {
        if busy_casting(world, player_oid) || is_teleporting(world, player_oid) {
            return;
        }
        let target = crate::game_loop::combat::target::current(world, player_oid);
        let mut s = settings(world, player_oid);
        if s.skill_index >= s.skills.len() {
            s.skill_index = 0;
        }
        let Some(&skill_id) = s.skills.get(s.skill_index) else {
            return;
        };
        // `player.getKnownSkill`, else a servitor's or the pet's known skill
        // or `PetSkillData` row; a pet's skill on reuse moves the order on and
        // ends the pass.
        let found = known_level(world, player_oid, skill_id)
            .map(|level| (player_oid, level))
            .or_else(|| summon_with_skill(world, player_oid, skill_id, true));
        let Some((caster, level)) = found else {
            s.skills.retain(|&x| x != skill_id);
            s.skill_index = 0;
            store(world, player_oid, s);
            return;
        };
        if caster != player_oid
            && world
                .objects
                .has_component::<crate::model::components::summons::PetOf>(&caster)
            && world
                .data
                .skill_data
                .get(skill_id, level)
                .is_some_and(|sk| {
                    crate::game_loop::skills::cast::is_skill_disabled(world, caster, sk)
                })
        {
            s.skill_index += 1;
            store(world, player_oid, s);
            return;
        }
        // Casting on self stops movement.
        if target == Some(player_oid) {
            store(world, player_oid, s);
            return;
        }
        let Some(target) = target.filter(|&t| !is_dead(world, t)) else {
            // `setQueuedSkill(null, …)`.
            if matches!(
                world
                    .objects
                    .get_component::<crate::model::components::combat::QueuedAction>(&player_oid),
                Some(crate::model::components::combat::QueuedAction::Skill { .. })
            ) {
                world
                    .objects
                    .remove_component::<crate::model::components::combat::QueuedAction>(
                        &player_oid,
                    );
            }
            store(world, player_oid, s);
            return;
        };
        if crate::game_loop::space::zones::has_zone_flag(
            world,
            target,
            crate::data::zone_data::ZoneKind::Peace,
        ) || !crate::game_loop::combat::target::is_auto_attackable(world, player_oid, target)
        {
            store(world, player_oid, s);
            return;
        }
        // Guards only in the NPC and Any modes.
        if crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_guard())
            && !matches!(
                crate::game_loop::automation::play::settings(world, player_oid)
                    .map_or(0, |p| p.next_target_mode),
                0 | 3
            )
        {
            store(world, player_oid, s);
            return;
        }
        s.skill_index += 1;
        store(world, player_oid, s);
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        if !can_use_magic(world, caster, target, &skill) {
            continue;
        }
        if caster != player_oid {
            // `pet.setTarget(target)` + `Summon.useMagic(skill, null, true,
            // false)`, which aims at the owner's target.
            crate::game_loop::servitor::summon_use_magic(
                world, player_oid, caster, &skill, true, false,
            );
            return;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic(
                world, cid, player_oid, skill_id, true, false,
            );
        }
        return;
    }
}

/// The first of the player's summons (servitors, then the pet, Java's
/// `SUMMON_SEARCH` order) that knows the skill, with its level.
fn summon_with_skill(
    world: &World,
    player_oid: i32,
    skill_id: i32,
    pet_tree: bool,
) -> Option<(i32, i32)> {
    crate::game_loop::servitor::summons_of(world, player_oid)
        .into_iter()
        .find_map(|summon| {
            summon_skill_level(world, summon, skill_id, pet_tree).map(|level| (summon, level))
        })
}

/// `summon.getKnownSkill(id)` — the summon's template skills, which the
/// `Creature` constructor copies in — then, with `pet_tree`,
/// `PetSkillData.getKnownSkill(summon, id)`.
fn summon_skill_level(
    world: &World,
    summon_oid: i32,
    skill_id: i32,
    pet_tree: bool,
) -> Option<i32> {
    let t = crate::game_loop::npc::npc_template(world, summon_oid)?;
    t.skill_list
        .iter()
        .find(|&&(id, _)| id == skill_id)
        .map(|&(_, level)| level)
        .or_else(|| {
            pet_tree
                .then(|| world.data.pet_skills.known_level(t.id, skill_id))
                .flatten()
        })
}

/// A summon's `doCast(skill)`: `SkillCaster.castSkill` resolves the skill's
/// target from the selection (`Skill.getTarget`, no ctrl, no shift) and casts
/// through `checkUseConditions`, without `useMagic`'s checks. The port keeps
/// no target on a summon; Java's buff loop resets it to the owner's after
/// each self cast, so the owner's target stands in for it.
fn summon_do_cast(world: &mut World, summon_oid: i32, selected: Option<i32>, skill: &Skill) {
    let Some(target) = crate::game_loop::skills::cast::resolve_handler_target(
        world,
        summon_oid,
        selected.unwrap_or(0),
        skill.target_type,
        skill,
        false,
    ) else {
        return;
    };
    crate::game_loop::npc::cast::cast_checked(world, summon_oid, target, skill);
}

/// `stopAutoUseTask`'s `resetSkillOrder`.
pub(crate) fn reset_skill_order(world: &mut World, player_oid: i32) {
    if let Some(s) = world
        .objects
        .get_component_mut::<AutoUseSettings>(&player_oid)
    {
        s.skill_index = 0;
    }
}

// ---------------------------------------------------------------------------
// The three sub-pages
// ---------------------------------------------------------------------------

/// `AutoPlay.PAGE_LIMIT`: rows per page.
const PAGE_LIMIT: usize = 7;

/// `SkillData.getSiegeSkills(true)`: Imprint of Light/Darkness, Build
/// Headquarters and Build Advanced Headquarters, kept off the skill page.
const SIEGE_SKILLS: [i32; 4] = [19034, 19035, 247, 326];

/// `.playskills` / `.playitems` / `.playpotion [page [id]]` — `AutoPlay.java`'s
/// three lists, seven rows a page, each row's button toggling its entry. The
/// pages open whatever the `EnableAuto*` switches say; a switch only decides
/// whether a press changes anything.
pub(crate) fn handle_voiced(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    command: &str,
    params: Option<&str>,
) {
    // `params.split(" ")`.
    let parts: Vec<&str> = params.map(|p| p.split(' ').collect()).unwrap_or_default();
    // J, fixed: Java's `Integer.parseInt` throws (and nothing is sent) on a
    // page or id that is not a number; here a bad page is page 1 and a bad id
    // toggles nothing.
    let toggle_id = parts.get(1).and_then(|v| v.parse::<i32>().ok());
    let requested_page = match params {
        None => 1,
        Some(_) => parts[0].parse::<i64>().unwrap_or(1),
    };
    let (file, token, empty, entries) = match command {
        "playskills" => {
            let skills = skill_entries(world, player_oid);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.skill
                && let Some(skill) = skills.iter().find(|sk| sk.id == id)
            {
                // `hasNegativeEffect()` (`effectPoint < 0`) files it under the
                // attack skills, anything else under the buffs.
                let bad = skill.is_bad();
                let mut s = settings(world, player_oid);
                toggle_in(if bad { &mut s.skills } else { &mut s.buffs }, id);
                store(world, player_oid, s);
            }
            let s = settings(world, player_oid);
            let rows: Vec<PageRow> = skills
                .iter()
                .map(|sk| PageRow {
                    id: sk.id,
                    icon: sk.icon.clone(),
                    name: sk.name.clone(),
                    on: s.buffs.contains(&sk.id) || s.skills.contains(&sk.id),
                })
                .collect();
            ("Skills.htm", "%skills%", "No skills found.", rows)
        }
        "playitems" => {
            let items = item_entries(world, player_oid, false);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.item
                && items.contains(&id)
            {
                let mut s = settings(world, player_oid);
                toggle_in(&mut s.supply_items, id);
                store(world, player_oid, s);
            }
            let s = settings(world, player_oid);
            let rows = item_rows(world, &items, |id| s.supply_items.contains(&id));
            ("Items.htm", "%items%", "No items found.", rows)
        }
        _ => {
            let items = item_entries(world, player_oid, true);
            if let Some(id) = toggle_id
                && world.cfg.auto_play.potion
                && items.contains(&id)
            {
                // The potion is a single slot: picking the current one clears it.
                let mut s = settings(world, player_oid);
                s.potion_item = if s.potion_item == id { 0 } else { id };
                store(world, player_oid, s);
            }
            let potion = settings(world, player_oid).potion_item;
            let rows = item_rows(world, &items, |id| potion == id);
            ("Potion.htm", "%items%", "No potions found.", rows)
        }
    };
    let body = page_body(command, empty, &entries, requested_page);
    let html = crate::game_loop::helpers::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/mods/AutoPlay/{file}", world.data.root),
    )
    .unwrap_or_else(|| format!("<html><body>{token}</body></html>"))
    .replace(token, &body);
    send_to_client(
        world,
        client_id,
        crate::network::server_packets::npc_html_message(0, &html),
    );
}

/// One listed skill or item.
struct PageRow {
    id: i32,
    icon: String,
    name: String,
    on: bool,
}

/// A press on a set-like list: remove the id if present, else add it.
fn toggle_in(list: &mut Vec<i32>, id: i32) {
    if let Some(pos) = list.iter().position(|&x| x == id) {
        list.remove(pos);
    } else {
        list.push(id);
    }
}

/// The skill page's list: the player's skills without the siege skills,
/// then its summons' (round 25), all without passives, toggles and
/// `DisabledSkillIds`. Java walks `getAllSkills()` (a
/// hash map, so in no set order; here by id), the transient clan skills
/// included, and then strikes the worn items' skills (`skills.remove(skill)`:
/// the same id and level), a learned one that matches included. Augment,
/// ensoul and enchant-option skills are never in the book.
fn skill_entries(world: &World, player_oid: i32) -> Vec<Skill> {
    let mut book: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .map(|b| b.0.iter().map(|(id, lv)| (*id, *lv)).collect())
        .unwrap_or_default();
    if let Some(clan) = world
        .objects
        .get_component::<crate::model::components::skills::ClanSkills>(&player_oid)
    {
        for (&id, &lv) in &clan.0 {
            if !book.iter().any(|&(b, _)| b == id) {
                book.push((id, lv));
            }
        }
    }
    // "Remove item skills": every skill of every worn item's template.
    let worn: Vec<(i32, i32)> = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player_oid)
        .map(|inv| {
            inv.equipped_items()
                .into_iter()
                .filter_map(|it| world.data.item_data.get(it.item_id))
                .flat_map(|t| {
                    t.item_skills
                        .iter()
                        .copied()
                        .chain(t.typed_skills.iter().map(|s| (s.skill_id, s.level)))
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .unwrap_or_default();
    book.sort_unstable();
    book.retain(|(id, _)| !SIEGE_SKILLS.contains(id));
    // Then each servitor's and the pet's skills: the template's
    // (`getAllSkills`) and every `PetSkillData` row (`getKnownSkills`). The
    // siege filter is the player's alone; `!skills.contains(skill)` keeps one
    // copy of an id and level.
    for summon in crate::game_loop::servitor::summons_of(world, player_oid) {
        let Some(t) = crate::game_loop::npc::npc_template(world, summon) else {
            continue;
        };
        for entry in t
            .skill_list
            .iter()
            .copied()
            .chain(world.data.pet_skills.known_skills(t.id))
        {
            if !book.contains(&entry) {
                book.push(entry);
            }
        }
    }
    book.into_iter()
        .filter(|entry| !worn.contains(entry))
        .filter(|(id, _)| !world.cfg.auto_play.disabled_skills.contains(id))
        .filter_map(|(id, lv)| world.data.skill_data.get(id, lv))
        .filter(|sk| !is_passive(sk) && !is_toggle(sk))
        .cloned()
        .collect()
}

/// The item pages' list, one entry per template in bag order: etc items
/// outside `DisabledItemIds` with a skill that is a healing potion
/// (`HP_RECOVER`, `potions`) or else continuous and not one (supply items).
fn item_entries(world: &World, player_oid: i32, potions: bool) -> Vec<i32> {
    let mut out = Vec::new();
    for item_id in inventory_item_ids(world, player_oid) {
        if out.contains(&item_id) || world.cfg.auto_play.disabled_items.contains(&item_id) {
            continue;
        }
        let Some(t) = world.data.item_data.get(item_id) else {
            continue;
        };
        if t.kind != crate::data::item_data::kinds::ItemKind::Etc {
            continue;
        }
        // `getAllSkills()`: the `NORMAL` pairs and every other type.
        let mut skills = t
            .item_skills
            .iter()
            .copied()
            .chain(t.typed_skills.iter().map(|s| (s.skill_id, s.level)));
        let fits = skills.any(|(id, lv)| {
            world.data.skill_data.get(id, lv).is_some_and(|sk| {
                let hp_recover = sk.abnormal_type == "HP_RECOVER";
                if potions {
                    hp_recover
                } else {
                    is_continuous(sk) && !hp_recover
                }
            })
        });
        if fits {
            out.push(item_id);
        }
    }
    out
}

fn item_rows(world: &World, items: &[i32], on: impl Fn(i32) -> bool) -> Vec<PageRow> {
    items
        .iter()
        .map(|&id| PageRow {
            id,
            icon: world.data.item_data.icon(id).to_string(),
            name: item_name(world, id),
            on: on(id),
        })
        .collect()
}

/// `AutoPlay.java`'s table and page footer. `countPageNumber` pages, a page
/// past the last shows the last.
///
/// J, fixed: Java alternates the row background on a counter it never
/// increments, so every row is black; here every other row is. A page below 1
/// (where Java's `subList` throws) shows page 1.
fn page_body(command: &str, empty: &str, rows: &[PageRow], requested: i64) -> String {
    let max = rows.len().div_ceil(PAGE_LIMIT);
    let page = usize::try_from(requested.max(1))
        .unwrap_or(usize::MAX)
        .min(max);
    let start = page.saturating_sub(1) * PAGE_LIMIT;
    let slice = &rows[start.min(rows.len())..(page * PAGE_LIMIT).min(rows.len())];
    if slice.is_empty() {
        return format!("<center><br>{empty}<br></center>");
    }
    let mut sb = String::new();
    for (row, r) in slice.iter().enumerate() {
        sb.push_str(if row % 2 == 0 {
            "<table width=\"295\" bgcolor=\"000000\"><tr>"
        } else {
            "<table width=\"295\"><tr>"
        });
        let (name, zoom) = if r.on {
            (r.name.clone(), "zoomout")
        } else {
            (
                format!("<font color=\"B09878\">{}</font>", r.name),
                "zoomin",
            )
        };
        sb.push_str(&format!(
            "<td height=40 width=40><img src=\"{}\" width=32 height=32></td><td width=190>{name}</td><td><button value=\" \" action=\"bypass voice .{command} {page} {}\" width=32 height=32 back=\"L2UI_CH3.mapbutton_{zoom}2\" fore=\"L2UI_CH3.mapbutton_{zoom}1\"></td>",
            r.icon, r.id
        ));
        sb.push_str("</tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>");
    }
    sb.push_str("<br><img src=\"L2UI.SquareGray\" width=295 height=1><table width=\"100%\" bgcolor=000000><tr>");
    if page > 1 {
        sb.push_str(&format!(
            "<td align=left width=70><a action=\"bypass voice .{command} {}\"><font color=\"CDB67F\">Previous</font></a></td>",
            page - 1
        ));
    } else {
        sb.push_str("<td align=left width=70><font color=\"B09878\">Previous</font></td>");
    }
    sb.push_str(&format!(
        "<td align=center width=100>Page {page} of {max}</td>"
    ));
    if page < max {
        sb.push_str(&format!(
            "<td align=right width=70><a action=\"bypass voice .{command} {}\"><font color=\"CDB67F\">Next</font></a></td>",
            page + 1
        ));
    } else {
        sb.push_str("<td align=right width=70><font color=\"B09878\">Next</font></td>");
    }
    sb.push_str("</tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>");
    sb
}

/// `SkillOperateType.isPassive()`.
fn is_passive(skill: &Skill) -> bool {
    skill.operate_code == "P"
}

/// `SkillOperateType.isToggle()`: `T`, `TG` and `AU`.
fn is_toggle(skill: &Skill) -> bool {
    matches!(skill.operate_code.as_str(), "T" | "TG" | "AU")
}

/// `Skill.isContinuous()`: `A2`–`A6`, `DA2`, `DA4`, `DA5` (`A3` being the
/// self-continuous one).
fn is_continuous(skill: &Skill) -> bool {
    matches!(
        skill.operate_code.as_str(),
        "A2" | "A3" | "A4" | "A5" | "A6" | "DA2" | "DA4" | "DA5"
    )
}

fn inventory_item_ids(world: &World, player_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| inv.items().iter().map(|i| i.item_id).collect())
        .unwrap_or_default()
}

// --- helpers ---------------------------------------------------------------

pub(crate) fn settings(world: &World, player_oid: i32) -> AutoUseSettings {
    world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .cloned()
        .unwrap_or_default()
}

/// One configured list, cloned alone. The 300 ms loops need an owned id list
/// (their bodies mutate `world`), but `settings()` clones all three `Vec`s to
/// hand out one — 3–4 times per active player per pass.
fn setting_list(
    world: &World,
    player_oid: i32,
    pick: fn(&AutoUseSettings) -> &Vec<i32>,
) -> Vec<i32> {
    world
        .objects
        .get_component::<AutoUseSettings>(&player_oid)
        .map(|s| pick(s).clone())
        .unwrap_or_default()
}

fn store(world: &mut World, player_oid: i32, s: AutoUseSettings) {
    world.objects.add_components(&player_oid, s);
}

fn forget_item(world: &mut World, player_oid: i32, item_id: i32) {
    let mut s = settings(world, player_oid);
    s.supply_items.retain(|&x| x != item_id);
    store(world, player_oid, s);
}

fn forget_skill(world: &mut World, player_oid: i32, skill_id: i32, buff: bool) {
    let mut s = settings(world, player_oid);
    if buff {
        s.buffs.retain(|&x| x != skill_id);
    } else {
        s.skills.retain(|&x| x != skill_id);
    }
    store(world, player_oid, s);
}

fn item_name(world: &World, item_id: i32) -> String {
    world
        .data
        .item_data
        .get(item_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| format!("Item {item_id}"))
}

fn known_level(world: &World, player_oid: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .and_then(|b| b.0.get(&skill_id).copied())
}

fn busy_casting(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player_oid)
}

fn is_teleporting(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.teleporting)
}

/// Java `isAttackingNow()`: a swing in flight.
fn is_attacking_now(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&oid)
        .is_some_and(|a| a.attack_end_tick > world.tick)
}

fn distance_3d(world: &World, a: i32, b: i32) -> Option<f64> {
    let p = crate::game_loop::space::position::maybe_position(world, a)?;
    let q = crate::game_loop::space::position::maybe_position(world, b)?;
    let (dx, dy, dz) = ((p.x - q.x) as f64, (p.y - q.y) as f64, (p.z - q.z) as f64);
    Some((dx * dx + dy * dy + dz * dz).sqrt())
}
