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
        let Some(level) = known_level(world, player_oid, skill_id) else {
            forget_skill(world, player_oid, skill_id, true);
            continue;
        };
        let Some(skill) = world.data.skill_data.get(skill_id, level).cloned() else {
            continue;
        };
        let target = crate::game_loop::combat::target::current(world, player_oid);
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
            && crate::game_loop::abnormal::has_buff(world, player_oid, skill_id)
        {
            continue;
        } else {
            Some(player_oid)
        };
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
        let Some(level) = known_level(world, player_oid, skill_id) else {
            s.skills.retain(|&x| x != skill_id);
            s.skill_index = 0;
            store(world, player_oid, s);
            return;
        };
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
        if !can_use_magic(world, player_oid, target, &skill) {
            continue;
        }
        if let Some(cid) = client_for_player(world, player_oid) {
            crate::game_loop::skills::cast::use_magic(
                world, cid, player_oid, skill_id, true, false,
            );
        }
        return;
    }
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

/// `.playskills` / `.playitems` / `.playpotion` — each lists what the player
/// could add and what they have added, with a toggle link per row. Java pages
/// these seven at a time; the port lists them whole, which is the same
/// information without the paging state.
pub(crate) fn handle_voiced(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    command: &str,
    args: &[&str],
) {
    // Java gates each page on its own config flag — a disabled one has no
    // button on the main panel and no handler behind it.
    let allowed = match command {
        "playskills" => world.cfg.auto_play.skill,
        "playitems" => world.cfg.auto_play.item,
        "playpotion" => world.cfg.auto_play.potion,
        _ => false,
    };
    if !allowed {
        return;
    }
    if let Some(&id) = args.first()
        && let Ok(id) = id.parse::<i32>()
    {
        toggle(world, player_oid, command, id);
    }
    send_page(world, client_id, player_oid, command);
}

/// Add or remove one entry (Java's per-row link).
fn toggle(world: &mut World, player_oid: i32, command: &str, id: i32) {
    let mut s = settings(world, player_oid);
    match command {
        "playskills" => {
            if world.cfg.auto_play.disabled_skills.contains(&id) {
                return;
            }
            // Java files a skill with a negative effect (`effectPoint < 0`)
            // under attack skills, everything else under buffs.
            let is_buff = world
                .data
                .skill_data
                .get(id, known_level(world, player_oid, id).unwrap_or(1))
                .is_some_and(|sk| !sk.is_bad());
            let list = if is_buff { &mut s.buffs } else { &mut s.skills };
            if let Some(pos) = list.iter().position(|&x| x == id) {
                list.remove(pos);
            } else {
                list.push(id);
            }
        }
        "playitems" => {
            if world.cfg.auto_play.disabled_items.contains(&id) {
                return;
            }
            if let Some(pos) = s.supply_items.iter().position(|&x| x == id) {
                s.supply_items.remove(pos);
            } else {
                s.supply_items.push(id);
            }
        }
        _ => {
            // The potion is a single slot: picking the current one clears it.
            s.potion_item = if s.potion_item == id { 0 } else { id };
        }
    }
    store(world, player_oid, s);
}

fn send_page(world: &World, client_id: u32, player_oid: i32, command: &str) {
    let (file, rows) = match command {
        "playskills" => ("Skills.htm", skill_rows(world, player_oid)),
        "playitems" => ("Items.htm", item_rows(world, player_oid)),
        _ => ("Potion.htm", potion_rows(world, player_oid)),
    };
    let html = crate::data::htm_cache::read_htm_for(
        world,
        player_oid,
        format!("{}data/html/mods/AutoPlay/{file}", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>%list%</body></html>".to_string())
    .replace("%list%", &rows);
    send_to_client(
        world,
        client_id,
        crate::network::server_packets::npc_html_message(0, &html),
    );
}

fn skill_rows(world: &World, player_oid: i32) -> String {
    let s = settings(world, player_oid);
    let mut ids: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player_oid)
        .map(|b| b.0.iter().map(|(id, lv)| (*id, *lv)).collect())
        .unwrap_or_default();
    ids.sort_unstable();
    let mut out = String::new();
    for (id, level) in ids {
        if world.cfg.auto_play.disabled_skills.contains(&id) {
            continue;
        }
        let on = s.buffs.contains(&id) || s.skills.contains(&id);
        let name = world
            .data
            .skill_data
            .get(id, level)
            .map(|sk| sk.name.clone())
            .unwrap_or_else(|| format!("Skill {id}"));
        out.push_str(&row(&name, on, "playskills", id));
    }
    out
}
fn inventory_item_ids(world: &World, player_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map(|inv| inv.items().iter().map(|i| i.item_id).collect())
        .unwrap_or_default()
}
fn item_rows(world: &World, player_oid: i32) -> String {
    let s = settings(world, player_oid);
    let mut ids: Vec<i32> = inventory_item_ids(world, player_oid);
    ids.sort_unstable();
    ids.dedup();
    let mut out = String::new();
    for id in ids {
        if world.cfg.auto_play.disabled_items.contains(&id) {
            continue;
        }
        // Only an item that *does* something on use can be auto-used.
        if item_skills(world, id).is_empty() {
            continue;
        }
        let name = item_name(world, id);
        out.push_str(&row(&name, s.supply_items.contains(&id), "playitems", id));
    }
    out
}

fn potion_rows(world: &World, player_oid: i32) -> String {
    let s = settings(world, player_oid);
    let mut ids: Vec<i32> = inventory_item_ids(world, player_oid);
    ids.sort_unstable();
    ids.dedup();
    let mut out = String::new();
    for id in ids {
        if item_skills(world, id).is_empty() {
            continue;
        }
        out.push_str(&row(
            &item_name(world, id),
            s.potion_item == id,
            "playpotion",
            id,
        ));
    }
    out
}

fn row(name: &str, on: bool, command: &str, id: i32) -> String {
    let box_img = if on {
        "L2UI.CheckBox_checked"
    } else {
        "L2UI.CheckBox"
    };
    format!(
        "<tr><td><img src=\"{box_img}\" width=16 height=16></td>\
         <td><a action=\"bypass voice .{command} {id}\">{name}</a></td></tr>"
    )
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
