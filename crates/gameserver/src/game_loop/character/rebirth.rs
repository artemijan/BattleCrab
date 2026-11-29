//! Java `RebirthManager` and the `Rebirth` bypass handler (`Custom/Rebirth.ini`,
//! the custom NPC 70001 "Consalvo"): a character at the minimum level pays
//! to go back to level 1 on its base class, earns tokens, and spends them on
//! the configured rebirth skills.
//!
//! - `rebirth_openmenu` shows `70001_dynamic.htm` filled in: the count, the
//!   chosen skills (each with a Reset button), the tokens held, the refund
//!   mode, and the Request Rebirth button below the maximum.
//! - `rebirth_confirmrequest` checks `RebirthAllow`, `RebirthMin`, the main
//!   class, not dead / in a duel / casting / attacking, and the count below
//!   `RebirthMaxCount`, then takes the price and reborns: the count is
//!   stored, the level drops to 1 (HP/MP/CP full), the class is set to the
//!   base class, every skill not whitelisted or in a protected group is
//!   forgotten, every available skill is given, the temporary skills come
//!   back, the character is saved; then the tokens, the effects, the
//!   announcements and the main window.
//! - `rebirth_selectskills` lists the class type's pool (mage or fighter),
//!   `rebirth_previewSkill <id>` one skill's page, `rebirth_confirmSkill <id>`
//!   buys it (one skill per rebirth up to `RebirthMaxSelectedSkills`), and
//!   `rebirth_resetSkill <id>` forgets it with the refund mode's tokens back.
//! - The chosen skills are given again by `rewardSkills` and
//!   `regiveTemporarySkills` while `RebirthAllow` is on.
//!
//! The `rebirth_system` table lives in [`World::rebirths`], loaded whole at
//! boot; every write goes to the table at once, as Java's statements do.
//!
//! Java quirks kept:
//! - a pool entry is `id,level,cost` split on `,` with trailing empties
//!   dropped: no level reads as 1, no cost as 1, a cost under 1 as 1, and an
//!   id that is not a number (or under 1) drops the entry; the pool is walked
//!   in `HashMap<Integer, String>` order, a repeated id keeping its first
//!   place and its last definition;
//! - a chosen skill no longer in the pool is dropped from the stored list
//!   whenever the list is read;
//! - the stored list is an `UPDATE`, so it is never written before the first
//!   rebirth inserts the row;
//! - the first rebirth inserts the row and a later one updates it; either
//!   failing ends the rebirth with "a database error" after the price is
//!   taken;
//! - the price and the tokens spent leave the bag with no `InventoryUpdate`
//!   (`Inventory.destroyItem`), adena only refreshing its counter;
//! - with `RebirthDeleteRestoreTemporarySkills` on, the chosen skills come
//!   back through `regiveTemporarySkills` and the reward step does not give
//!   them again; off, they are given there;
//! - the main window after a rebirth is sent with no NPC (object id 0).
//!
//! Differences:
//! - the "operation in progress" guards cannot trip on the single game
//!   thread, so the busy line is never sent;
//! - the skill wipe and `regiveTemporarySkills` cover the learned skills
//!   (the skill book, hero and noble skills included). Item, option and clan
//!   skills live in their own components here and are left in place, which
//!   is what Java's `reloadEquippedItems` and clan re-grants restore.

use std::collections::{HashMap, HashSet};

use crate::data::skill_tree::ProtectedTree;
use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::model::inventory::Inventory;
use crate::network::server_packets;
use crate::world::World;

const SKILLS_PER_ROW: usize = 3;
const SKILL_ICON_PADDING_THRESHOLD: i32 = 1000;
const MAIN_WINDOW_FILE: &str = "data/html/default/70001_dynamic.htm";

/// The `Rebirth` handler's commands, as `BypassHandler` registers them.
pub(crate) const COMMANDS: [&str; 6] = [
    "rebirth_openmenu",
    "rebirth_confirmrequest",
    "rebirth_selectskills",
    "rebirth_previewSkill",
    "rebirth_confirmSkill",
    "rebirth_resetSkill",
];

/// `Rebirth.onCommand`. `origin` is the creature the window came from.
pub(crate) fn bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    origin: Option<i32>,
    command: &str,
) -> bool {
    let object_id = origin.unwrap_or(0);
    if command == "rebirth_openmenu" {
        display_main_window(world, client_id, player, object_id);
        return true;
    }
    if command == "rebirth_confirmrequest" {
        request_rebirth(world, client_id, player);
        return true;
    }
    if command == "rebirth_selectskills" {
        display_skill_selection_window(world, client_id, player, object_id);
        return true;
    }
    let with_skill: [(&str, fn(&mut World, u32, i32, i32, i32)); 3] = [
        ("rebirth_previewSkill", display_skill_preview_window),
        ("rebirth_confirmSkill", acquire_rebirth_skill),
        ("rebirth_resetSkill", reset_rebirth_skill),
    ];
    for (prefix, action) in with_skill {
        if command.starts_with(prefix) {
            match parse_skill_id(command) {
                Some(skill_id) => action(world, client_id, player, object_id, skill_id),
                None => helpers::send_message(world, client_id, "Invalid skill."),
            }
            return true;
        }
    }
    false
}

/// `parseSkillId`: the number after the first space.
fn parse_skill_id(command: &str) -> Option<i32> {
    let space = command.find(' ').filter(|&i| i > 0)?;
    command[space + 1..].trim().parse().ok()
}

// ---------------------------------------------------------------------------
// The skill pool
// ---------------------------------------------------------------------------

/// Java `String.split(",")`: trailing empty parts dropped.
fn parts(definition: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = definition.split(',').collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

/// `getSkillId`: 0 when invalid.
fn skill_id_of(definition: &str) -> i32 {
    let parts = parts(definition);
    if parts.len() < 2 {
        return 0;
    }
    parts[0].trim().parse().unwrap_or(0)
}

/// `getSkillLevel`: 1 when invalid.
fn skill_level_of(definition: &str) -> i32 {
    let parts = parts(definition);
    if parts.len() < 2 {
        return 1;
    }
    parts[1].trim().parse().unwrap_or(1)
}

/// `getSkillCost`: at least 1, 1 when invalid.
fn skill_cost_of(definition: &str) -> i32 {
    let parts = parts(definition);
    if parts.len() < 3 {
        return 1;
    }
    parts[2].trim().parse::<i32>().map_or(1, |cost| cost.max(1))
}

/// `getRefundAmount`.
fn refund_amount(world: &World, cost: i32) -> i32 {
    match world.cfg.rebirth.skill_refund_mode.as_str() {
        "FULL" => cost,
        "MID" => cost / 2,
        _ => 0,
    }
}

/// `createSkillDefinitionMap(getSkillPool(player))`: the class type's pool
/// by skill id, in Java's `HashMap` order.
struct Pool {
    order: Vec<i32>,
    by_id: HashMap<i32, String>,
}

impl Pool {
    fn of(world: &World, player: i32) -> Self {
        let mage = world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| crate::model::class_names::is_mage(p.class_id));
        let cfg = &world.cfg.rebirth;
        let definitions = if mage {
            &cfg.mage_skills
        } else {
            &cfg.fighter_skills
        };
        let mut inserted = Vec::new();
        let mut by_id = HashMap::new();
        for definition in definitions {
            let skill_id = skill_id_of(definition);
            if skill_id <= 0 {
                tracing::warn!(
                    "Skipping invalid rebirth skill definition while building index: playerId={player} definition={definition}"
                );
                continue;
            }
            if by_id.insert(skill_id, definition.clone()).is_none() {
                inserted.push(skill_id);
            }
        }
        Self {
            order: crate::data::pet_data::java_hash_insertion_order(inserted),
            by_id,
        }
    }

    fn get(&self, skill_id: i32) -> Option<&str> {
        self.by_id.get(&skill_id).map(String::as_str)
    }
}

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

/// `getRebirthLevel` / `getCount`.
pub(crate) fn rebirth_count(world: &World, player: i32) -> i32 {
    world.rebirths.get(&player).map_or(0, |r| r.0)
}

/// `getSelectedSkills`: the stored list, unparsable entries skipped.
fn stored_skills(world: &World, player: i32) -> Vec<i32> {
    let Some((_, data)) = world.rebirths.get(&player) else {
        return Vec::new();
    };
    if data.is_empty() {
        return Vec::new();
    }
    parts(data)
        .into_iter()
        .filter_map(|v| v.trim().parse().ok())
        .collect()
}

/// `saveSelectedSkills`: an `UPDATE` of the row, if there is one.
fn save_selected_skills(world: &mut World, player: i32, skills: &[i32]) {
    let joined = skills
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    if let Some(row) = world.rebirths.get_mut(&player) {
        row.1 = joined.clone();
    }
    let _ = world.db.send(DbCommand::SaveRebirthSkills {
        char_id: player,
        skills: joined,
    });
}

/// `loadValidatedSelectedSkills`: the stored skills still in the pool; a
/// dropped one rewrites the list.
fn validated_skills(world: &mut World, player: i32, pool: &Pool) -> Vec<i32> {
    let stored = stored_skills(world, player);
    if stored.is_empty() {
        return stored;
    }
    let valid: Vec<i32> = stored
        .iter()
        .copied()
        .filter(|id| pool.by_id.contains_key(id))
        .collect();
    if valid.len() != stored.len() {
        save_selected_skills(world, player, &valid);
    }
    valid
}

// ---------------------------------------------------------------------------
// The windows
// ---------------------------------------------------------------------------

fn item_count(world: &World, player: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(item_id))
        .map_or(0, |it| it.count)
}

fn icon(skill_id: i32) -> String {
    if skill_id < SKILL_ICON_PADDING_THRESHOLD {
        format!("0{skill_id}")
    } else {
        skill_id.to_string()
    }
}

fn send_html(world: &World, client_id: u32, object_id: i32, html: &str) {
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(object_id, html),
    );
}

/// The cell `buildAcquiredSkillsHtml` and the selection window write for a
/// skill: its icon, name, level and cost.
fn skill_cell(html: &mut String, skill_id: i32, name: &str, level: i32, cost: i32) {
    html.push_str("<td width=90 align=center>");
    html.push_str(&format!(
        "<img src=\"icon.skill{}\" width=32 height=32><br1>",
        icon(skill_id)
    ));
    html.push_str(&format!("<font color=\"FFDD99\">{name}</font><br1>"));
    html.push_str(&format!("<font color=\"FFFF99\">Lv. {level}</font><br1>"));
    html.push_str(&format!("<font color=\"99FF99\">Cost: {cost}</font><br1>"));
}

/// `buildAcquiredSkillsHtml`.
fn acquired_skills_html(world: &World, selected: &[i32], pool: &Pool, show_reset: bool) -> String {
    if selected.is_empty() {
        return "<center><font color=\"AAAAAA\">You don't have any skills selected yet.</font></center>".to_string();
    }
    let mut html = String::from("<table width=270 border=0 cellpadding=2 cellspacing=2><tr>");
    let mut column = 0;
    for &skill_id in selected {
        let Some(definition) = pool.get(skill_id) else {
            continue;
        };
        let level = skill_level_of(definition);
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        if column == SKILLS_PER_ROW {
            html.push_str("</tr><tr>");
            column = 0;
        }
        skill_cell(
            &mut html,
            skill_id,
            &skill.name,
            level,
            skill_cost_of(definition),
        );
        if show_reset {
            html.push_str(&format!(
                "<button value=\"Reset\" action=\"bypass -h rebirth_resetSkill {skill_id}\" width=65 height=18 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"><br1>"
            ));
        }
        html.push_str("</td>");
        column += 1;
    }
    html.push_str("</tr></table>");
    html
}

/// `displayMainWindow(player, objectId)`.
fn display_main_window(world: &mut World, client_id: u32, player: i32, object_id: i32) {
    let pool = Pool::of(world, player);
    let selected = validated_skills(world, player, &pool);
    let count = rebirth_count(world, player);
    send_main_window(world, client_id, player, object_id, &selected, count, &pool);
}

/// The private `displayMainWindow`.
fn send_main_window(
    world: &World,
    client_id: u32,
    player: i32,
    object_id: i32,
    selected: &[i32],
    count: i32,
    pool: &Pool,
) {
    let cfg = &world.cfg.rebirth;
    let tokens = item_count(world, player, cfg.reward_item_id);
    let html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}{MAIN_WINDOW_FILE}", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string());
    let button = if count < cfg.max_count {
        "<button value=\"Request Rebirth\" action=\"bypass -h rebirth_confirmrequest\" width=130 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">".to_string()
    } else {
        "<font color=AAAAAA>Max Rebirth reached.</font>".to_string()
    };
    let html = html
        .replace("%rebirth_count%", &format!("{count}/{}", cfg.max_count))
        .replace(
            "%rebirth_icons%",
            &acquired_skills_html(world, selected, pool, true),
        )
        .replace(
            "%next_skill_icon%",
            "<img src=\"icon.etc_coins_gold_i00\" width=32 height=32>",
        )
        .replace("%next_skill_name%", "Rebirth Tokens")
        .replace("%next_skill_lvl%", &tokens.to_string())
        .replace(
            "%next_skill_desc%",
            &format!("Refund mode: {}", cfg.skill_refund_mode),
        )
        .replace("%rebirth_button%", &button);
    send_html(world, client_id, object_id, &html);
}

/// `displaySkillSelectionWindow`.
fn display_skill_selection_window(world: &mut World, client_id: u32, player: i32, object_id: i32) {
    let count = rebirth_count(world, player);
    if count <= 0 {
        helpers::send_message(
            world,
            client_id,
            "You must perform at least one Rebirth before selecting skills.",
        );
        return;
    }
    let pool = Pool::of(world, player);
    if pool.by_id.is_empty() {
        helpers::send_message(
            world,
            client_id,
            "There are no skills configured for your class. Contact an administrator.",
        );
        return;
    }
    let selected = validated_skills(world, player, &pool);
    let owned: HashSet<i32> = selected.iter().copied().collect();
    let cfg = &world.cfg.rebirth;
    let allowed = count.min(cfg.max_selected_skills);
    let mut html = String::from("<html><body><center>");
    html.push_str("<title>Select your Rebirth Skills</title>");
    html.push_str(&format!(
        "<br><font color=LEVEL>Maximum allowed: {allowed} skill(s)</font><br1>"
    ));
    html.push_str(&format!(
        "<font color=99FF99>Tokens available: {}</font><br><br>",
        item_count(world, player, cfg.reward_item_id)
    ));
    html.push_str("<table width=280 cellpadding=4 cellspacing=2><tr>");
    let mut column = 0;
    for &skill_id in &pool.order {
        let definition = &pool.by_id[&skill_id];
        let level = skill_level_of(definition);
        if level <= 0 {
            continue;
        }
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        if column == SKILLS_PER_ROW {
            html.push_str("</tr><tr>");
            column = 0;
        }
        skill_cell(
            &mut html,
            skill_id,
            &skill.name,
            level,
            skill_cost_of(definition),
        );
        if owned.contains(&skill_id) {
            html.push_str("<font color=AAAAAA>Owned</font>");
        } else if selected.len() as i32 >= allowed {
            html.push_str("<font color=AAAAAA>Limit reached</font>");
        } else {
            html.push_str(&format!(
                "<button value=\"Choose\" action=\"bypass -h rebirth_previewSkill {skill_id}\" width=55 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
            ));
        }
        html.push_str("</td>");
        column += 1;
    }
    html.push_str("</tr></table><br>");
    html.push_str("<button value=\"Return\" action=\"bypass -h rebirth_openmenu\" width=95 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">");
    html.push_str("</center></body></html>");
    send_html(world, client_id, object_id, &html);
}

/// `displaySkillPreviewWindow(player, objectId, skillId)`.
fn display_skill_preview_window(
    world: &mut World,
    client_id: u32,
    player: i32,
    object_id: i32,
    skill_id: i32,
) {
    let pool = Pool::of(world, player);
    let saved = validated_skills(world, player, &pool);
    let count = rebirth_count(world, player);
    send_preview(
        world, client_id, player, object_id, skill_id, &pool, &saved, count,
    );
}

/// The private `displaySkillPreviewWindow`.
#[allow(clippy::too_many_arguments)]
fn send_preview(
    world: &World,
    client_id: u32,
    player: i32,
    object_id: i32,
    skill_id: i32,
    pool: &Pool,
    saved: &[i32],
    count: i32,
) {
    let Some(definition) = pool.get(skill_id) else {
        helpers::send_message(world, client_id, "Invalid skill.");
        return;
    };
    let level = skill_level_of(definition);
    let Some(skill) = world.data.skill_data.get(skill_id, level) else {
        helpers::send_message(world, client_id, "Invalid skill.");
        return;
    };
    let cfg = &world.cfg.rebirth;
    let cost = skill_cost_of(definition);
    let allowed = count.min(cfg.max_selected_skills);
    let tokens = item_count(world, player, cfg.reward_item_id);
    let already = saved.contains(&skill_id);
    let limit_reached = saved.len() as i32 >= allowed;
    let enough = tokens >= i64::from(cost);
    let mut html = String::from("<html><body><center>");
    html.push_str("<br>");
    html.push_str("<font color=\"LEVEL\">Rebirth Manager</font><br>");
    html.push_str("<table width=280 border=0 cellpadding=4 cellspacing=2>");
    html.push_str("<tr><td width=95 align=center>");
    html.push_str("<font color=\"66CC66\">Your Rebirths</font><br1>");
    html.push_str(&format!(
        "<font color=\"FFFF99\">{count}/{}</font><br1>",
        cfg.max_count
    ));
    html.push_str(&format!("<font color=\"99FF99\">Tokens: {tokens}</font>"));
    html.push_str("</td><td width=95 align=center>");
    html.push_str(&format!(
        "<img src=\"icon.skill{}\" width=32 height=32><br1>",
        icon(skill_id)
    ));
    html.push_str(&format!(
        "<font color=\"FFDD99\">{}</font><br1>",
        skill.name
    ));
    html.push_str(&format!("<font color=\"FFFF99\">Lv. {level}</font><br1>"));
    html.push_str(&format!("<font color=\"99FF99\">Cost: {cost}</font>"));
    html.push_str("</td></tr></table>");
    html.push_str("<br1>");
    html.push_str(&format!(
        "<font color=\"LEVEL\">This purchase consumes {cost} token(s).</font><br1>"
    ));
    html.push_str(&format!(
        "<font color=\"LEVEL\">Refund: {}</font><br1>",
        cfg.skill_refund_mode
    ));
    html.push_str("<font color=\"66CC66\">Rebirth Skills Obtained</font><br1>");
    html.push_str(&acquired_skills_html(world, saved, pool, false));
    html.push_str("<br1>");
    if !already && !limit_reached && enough {
        html.push_str(&format!(
            "<button value=\"Confirm\" action=\"bypass -h rebirth_confirmSkill {skill_id}\" width=95 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"><br1>"
        ));
    } else {
        if already {
            html.push_str("<font color=AAAAAA>Already selected.</font><br1>");
        }
        if limit_reached {
            html.push_str("<font color=AAAAAA>Skill limit reached.</font><br1>");
        }
        if !enough {
            html.push_str("<font color=FF6666>Not enough tokens.</font><br1>");
        }
    }
    html.push_str("<button value=\"Return\" action=\"bypass -h rebirth_selectskills\" width=95 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">");
    html.push_str("</center></body></html>");
    send_html(world, client_id, object_id, &html);
}

// ---------------------------------------------------------------------------
// Buying and resetting skills
// ---------------------------------------------------------------------------

/// `acquireRebirthSkill`.
fn acquire_rebirth_skill(
    world: &mut World,
    client_id: u32,
    player: i32,
    object_id: i32,
    skill_id: i32,
) {
    let pool = Pool::of(world, player);
    let mut saved = validated_skills(world, player, &pool);
    let count = rebirth_count(world, player);
    let refuse = |world: &World, saved: &[i32], text: &str| {
        helpers::send_message(world, client_id, text);
        send_main_window(world, client_id, player, object_id, saved, count, &pool);
    };
    if count <= 0 {
        refuse(
            world,
            &saved,
            "You must perform at least one Rebirth before selecting skills.",
        );
        return;
    }
    if saved.contains(&skill_id) {
        refuse(world, &saved, "You already own this rebirth skill.");
        return;
    }
    let allowed = count.min(world.cfg.rebirth.max_selected_skills);
    if saved.len() as i32 >= allowed {
        refuse(
            world,
            &saved,
            &format!("You have reached the maximum number of skills allowed. ({allowed})."),
        );
        return;
    }
    let Some(definition) = pool.get(skill_id).map(str::to_string) else {
        refuse(
            world,
            &saved,
            "This skill is not configured for your class.",
        );
        return;
    };
    let cost = skill_cost_of(&definition);
    let token = world.cfg.rebirth.reward_item_id;
    if !consume_item(
        world,
        client_id,
        player,
        token,
        i64::from(cost),
        "rebirth token",
    ) {
        send_preview(
            world, client_id, player, object_id, skill_id, &pool, &saved, count,
        );
        return;
    }
    saved.push(skill_id);
    save_selected_skills(world, player, &saved);
    grant_skills(world, player, &pool, &saved);
    play_select_fx(world, player);
    helpers::send_message(world, client_id, "Rebirth skill purchased successfully.");
    send_main_window(world, client_id, player, object_id, &saved, count, &pool);
}

/// `resetRebirthSkill`.
fn reset_rebirth_skill(
    world: &mut World,
    client_id: u32,
    player: i32,
    object_id: i32,
    skill_id: i32,
) {
    let pool = Pool::of(world, player);
    let mut saved = validated_skills(world, player, &pool);
    let count = rebirth_count(world, player);
    if !saved.contains(&skill_id) {
        helpers::send_message(world, client_id, "You do not own this rebirth skill.");
        send_main_window(world, client_id, player, object_id, &saved, count, &pool);
        return;
    }
    let Some(definition) = pool.get(skill_id).map(str::to_string) else {
        helpers::send_message(world, client_id, "The configured skill data is invalid.");
        send_main_window(world, client_id, player, object_id, &saved, count, &pool);
        return;
    };
    let level = skill_level_of(&definition);
    let refund = refund_amount(world, skill_cost_of(&definition));
    saved.retain(|&id| id != skill_id);
    save_selected_skills(world, player, &saved);
    // `removeSkill(skill, true)` takes the skill whatever its level.
    if world.data.skill_data.get(skill_id, level).is_some() {
        crate::game_loop::items::item_skills::remove_skill(world, player, skill_id, true, true);
    }
    crate::game_loop::admin::refresh_skill_list(world, player);
    let cfg = &world.cfg.rebirth;
    if refund > 0 {
        let token = cfg.reward_item_id;
        crate::game_loop::character::inventory::give_reward(
            world,
            client_id,
            player,
            token,
            i64::from(refund),
        );
        helpers::send_message(
            world,
            client_id,
            &format!("Refunded {refund} rebirth token(s)."),
        );
    } else {
        let text = format!(
            "Skill removed. Refund mode {} returned no tokens.",
            cfg.skill_refund_mode
        );
        helpers::send_message(world, client_id, &text);
    }
    send_main_window(world, client_id, player, object_id, &saved, count, &pool);
}

/// `consumeItem`: the first stack of `item_id` must hold `amount`; it then
/// leaves the bag silently (`Inventory.destroyItem`).
fn consume_item(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    amount: i64,
    reason: &str,
) -> bool {
    if item_id <= 0 || amount <= 0 || amount > i64::from(i32::MAX) {
        return false;
    }
    let first = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(item_id).copied());
    let Some(item) = first.filter(|it| it.count >= amount) else {
        let name = first
            .and_then(|_| world.data.item_data.get(item_id))
            .map_or_else(|| format!("Item {item_id}"), |t| t.name.clone());
        helpers::send_message(
            world,
            client_id,
            &format!("You need at least {amount} [ {name} ] for {reason}."),
        );
        return false;
    };
    let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) else {
        return false;
    };
    inv.remove_by_object_id(item.object_id, amount);
    if item_id == crate::data::item_data::ADENA_ID {
        let packet = crate::network::enter_world::ex_adena_inven_count(inv);
        helpers::send_to_client(world, client_id, packet);
    }
    true
}

// ---------------------------------------------------------------------------
// The rebirth
// ---------------------------------------------------------------------------

/// `requestRebirth`.
fn request_rebirth(world: &mut World, client_id: u32, player: i32) {
    let cfg = world.cfg.rebirth.clone();
    let say = |world: &World, text: &str| helpers::send_message(world, client_id, text);
    if !cfg.allow {
        say(world, "Rebirth is disabled by configuration.");
        return;
    }
    let Some((level, class_index)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.level, p.class_index))
    else {
        return;
    };
    if level < cfg.min_level {
        say(
            world,
            &format!(
                "You do not meet the minimum level for Rebirth ({}).",
                cfg.min_level
            ),
        );
        return;
    }
    if class_index != 0 {
        say(world, "Switch to your main class to request Rebirth.");
        return;
    }
    let attacking = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&player)
        .is_some_and(|a| world.tick < a.attack_end_tick);
    if helpers::is_alike_dead(world, player)
        || crate::game_loop::combat::duel::is_in_duel(world, player)
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&player)
        || attacking
    {
        say(world, "You cannot request Rebirth right now.");
        return;
    }
    let count = rebirth_count(world, player);
    if count >= cfg.max_count {
        say(world, "You are currently at your maximum rebirth count.");
        return;
    }
    if !consume_item(
        world,
        client_id,
        player,
        cfg.item_id,
        i64::from(cfg.item_amount),
        "rebirth request",
    ) {
        return;
    }
    grant_rebirth(world, client_id, player, count + 1, count == 0);
}

/// `grantRebirth`.
fn grant_rebirth(world: &mut World, client_id: u32, player: i32, new_count: i32, first: bool) {
    // The count first: an insert over a row, or an update with none, fails.
    let stored = if first {
        match world.rebirths.entry(player) {
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(row) => {
                row.insert((1, String::new()));
                let _ = world
                    .db
                    .send(DbCommand::InsertFirstRebirth { char_id: player });
                true
            }
        }
    } else if let Some(row) = world.rebirths.get_mut(&player) {
        row.0 = new_count;
        let _ = world.db.send(DbCommand::UpdateRebirthCount {
            char_id: player,
            count: new_count,
        });
        true
    } else {
        false
    };
    if !stored {
        helpers::send_message(
            world,
            client_id,
            "Rebirth could not be completed due to a database error.",
        );
        return;
    }

    reset_to_level_one(world, player);
    let base_class = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.base_class_id);
    crate::game_loop::character::subclass::set_class_id(world, player, base_class);
    if world.cfg.rebirth.delete_all_skills {
        let known: Vec<(i32, i32)> = world
            .objects
            .get_component::<SkillBook>(&player)
            .map(|b| {
                let mut skills: Vec<(i32, i32)> = b.0.iter().map(|(&id, &l)| (id, l)).collect();
                skills.sort_unstable();
                skills
            })
            .unwrap_or_default();
        for (skill_id, level) in known {
            if world.cfg.rebirth.skill_delete_whitelist.contains(&skill_id)
                || is_protected_by_group(world, player, skill_id, level)
            {
                continue;
            }
            crate::game_loop::items::item_skills::remove_skill(world, player, skill_id, true, true);
        }
    }
    crate::game_loop::combat::death::progression::give_available_skills(world, player, true, true);
    if world.cfg.rebirth.delete_restore_temporary_skills {
        regive_temporary_skills(world, player);
    }
    crate::game_loop::net::store_player_now(world, player);

    // The post-commit section.
    let pool = Pool::of(world, player);
    let selected = validated_skills(world, player, &pool);
    grant_reward_tokens(world, client_id, player);
    if !world.cfg.rebirth.delete_restore_temporary_skills {
        grant_skills(world, player, &pool, &selected);
    }
    crate::game_loop::admin::refresh_skill_list(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    broadcast_status_update(world, player);
    display_congrats(world, client_id, player, new_count);
    helpers::send_message(
        world,
        client_id,
        "Rebirth applied successfully. You have been reborn!",
    );
    send_main_window(world, client_id, player, 0, &selected, new_count, &pool);
    helpers::send_message(
        world,
        client_id,
        "Use your rebirth tokens to purchase skills.",
    );
}

/// The level half of `grantRebirth`: `getStat().setLevel(1)` and the exp
/// above level 1 removed, then HP/MP/CP full and a `UserInfo` — only when
/// the character holds more than level 1's exp.
fn reset_to_level_one(world: &mut World, player: i32) {
    let target = world.data.experience.exp_for_level(1);
    let Some(current) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.exp)
    else {
        return;
    };
    if current <= target {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.level = 1;
    }
    crate::game_loop::combat::death::progression::remove_exp_and_sp(
        world,
        player,
        current - target,
        0,
    );
    crate::game_loop::skills::effects::recompute_max_vitals(world, player);
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&player)
    {
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::PlayerVitals>(&player)
    {
        v.cur_cp = f64::from(v.max_cp);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// `Player.broadcastStatusUpdate`.
fn broadcast_status_update(world: &World, player: i32) {
    use server_packets::status_update_type as t;
    let Some((vitals, pvitals)) = helpers::vitals_pair(world, player) else {
        return;
    };
    broadcast::broadcast_including_self(
        world,
        player,
        &server_packets::status_update(
            player,
            &[
                (t::MAX_HP, vitals.max_hp),
                (t::CUR_HP, vitals.cur_hp as i32),
                (t::MAX_MP, vitals.max_mp),
                (t::CUR_MP, vitals.cur_mp as i32),
                (t::MAX_CP, pvitals.max_cp),
                (t::CUR_CP, pvitals.cur_cp as i32),
            ],
        ),
    );
}

/// `grantRewardTokens`.
fn grant_reward_tokens(world: &mut World, client_id: u32, player: i32) {
    let (item_id, amount) = (
        world.cfg.rebirth.reward_item_id,
        world.cfg.rebirth.reward_item_amount,
    );
    if item_id <= 0 || amount <= 0 {
        return;
    }
    crate::game_loop::character::inventory::give_reward(
        world,
        client_id,
        player,
        item_id,
        i64::from(amount),
    );
    helpers::send_message(
        world,
        client_id,
        &format!("You received {amount} rebirth token(s)."),
    );
}

/// `isProtectedByGroup`.
fn is_protected_by_group(world: &World, player: i32, skill_id: i32, level: i32) -> bool {
    let groups = &world.cfg.rebirth.delete_protected_skill_groups;
    if groups.is_empty() {
        return false;
    }
    let on = |name: &str| groups.contains(name);
    let trees = &world.data.skill_trees;
    let base_class = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.base_class_id);
    let in_list = |list: &[(i32, i32)]| list.contains(&(skill_id, level));
    if on("STARTING_CLASS") {
        // `getRootClassId`: classList.xml's chain, else the enum's.
        let root = world
            .data
            .class_list
            .root_class(base_class)
            .unwrap_or_else(|| crate::model::class_names::root(base_class));
        if crate::model::class_names::class_name(root).is_some()
            && trees.tree_contains(ProtectedTree::CompleteClass(root), skill_id, level)
        {
            return true;
        }
    }
    let tree = |kind| trees.tree_contains(kind, skill_id, level);
    (on("COMMON") && tree(ProtectedTree::Common))
        || (on("FISHING") && tree(ProtectedTree::Fishing))
        || (on("NOBLE") && in_list(trees.noble_skills()))
        || (on("HERO") && in_list(trees.hero_skills()))
        || (on("CLAN")
            && world
                .data
                .pledge_skill_trees
                .contains(false, skill_id, level))
        || (on("SUBPLEDGE")
            && world
                .data
                .pledge_skill_trees
                .contains(true, skill_id, level))
        || (on("COLLECT") && tree(ProtectedTree::Collect))
        || (on("SUBCLASS") && tree(ProtectedTree::SubClass))
        || (on("TRANSFORM") && tree(ProtectedTree::Transform))
        || (on("TRANSFER")
            && crate::model::class_names::class_name(base_class).is_some()
            && tree(ProtectedTree::Transfer(base_class)))
}

/// `Player.regiveTemporarySkills`, over the skills this port keeps in the
/// skill book: the noble and hero trees, then the chosen rebirth skills.
fn regive_temporary_skills(world: &mut World, player: i32) {
    let Some((noble, hero)) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| (p.is_noble, p.is_hero))
    else {
        return;
    };
    if noble {
        crate::game_loop::admin::hero::set_noble(world, player, true);
    }
    if hero {
        crate::game_loop::admin::hero::set_hero(world, player, true);
    }
    if world.cfg.rebirth.allow {
        grant_rebirth_skills(world, player);
    }
}

/// `displayCongrats`.
fn display_congrats(world: &mut World, client_id: u32, player: i32, count: i32) {
    let cfg = world.cfg.rebirth.clone();
    if cfg.finish_social_id > 0 {
        broadcast::broadcast_including_self(
            world,
            player,
            &server_packets::social_action(player, cfg.finish_social_id),
        );
    }
    if cfg.finish_effect_skill_id > 0 {
        broadcast_self_skill(
            world,
            player,
            cfg.finish_effect_skill_id,
            cfg.finish_effect_skill_level,
        );
    }
    let name = helpers::player_name_or_empty(world, player);
    let fill = |text: &str| {
        text.replace("%player%", &name)
            .replace("%rebirth_count%", &count.to_string())
            .replace("%max_rebirth%", &cfg.max_count.to_string())
    };
    let position = match cfg.screen_message_position.as_str() {
        "TOP_LEFT" => 1,
        "TOP_RIGHT" => 3,
        "MIDDLE_LEFT" => 4,
        "MIDDLE_CENTER" => 5,
        "MIDDLE_RIGHT" => 6,
        "BOTTOM_CENTER" => 7,
        "BOTTOM_RIGHT" => 8,
        _ => 2,
    };
    if cfg.screen_message_enabled {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::ex_show_screen_message(
                &fill(&cfg.screen_message),
                position,
                cfg.screen_message_time,
            ),
        );
    }
    if cfg.global_announcement_enabled {
        let chat = if cfg.global_announcement_critical {
            crate::enums::ChatType::CriticalAnnounce
        } else {
            crate::enums::ChatType::Announcement
        };
        let packet =
            server_packets::creature_say(0, chat, "", &fill(&cfg.global_announcement), None, None);
        world.broadcast_to_all_online(&packet);
    }
    helpers::send_message(
        world,
        client_id,
        &format!("Congratulations {name}! You have been Reborn!"),
    );
}

/// `playRebirthSelectFx`.
fn play_select_fx(world: &World, player: i32) {
    let cfg = &world.cfg.rebirth;
    if cfg.select_social_id > 0 {
        broadcast::broadcast_including_self(
            world,
            player,
            &server_packets::social_action(player, cfg.select_social_id),
        );
    }
    if cfg.select_effect_skill_id > 0 {
        broadcast_self_skill(
            world,
            player,
            cfg.select_effect_skill_id,
            cfg.select_effect_skill_level,
        );
    }
}

/// `broadcastPacket(new MagicSkillUse(player, player, id, level, 1, 0))`.
fn broadcast_self_skill(world: &World, player: i32, skill_id: i32, level: i32) {
    let (Some(p), Some(pos)) = (
        world.objects.get_component::<Player>(&player),
        world
            .objects
            .get_component::<crate::model::components::space::Position>(&player),
    ) else {
        return;
    };
    let packet = server_packets::magic_skill_use(
        p,
        pos,
        (player, pos.x, pos.y, pos.z),
        skill_id,
        level,
        1,
        -1,
        0,
    );
    broadcast::broadcast_including_self(world, player, &packet);
}

/// `grantRebirthSkills(player)`: the chosen skills, from `rewardSkills` and
/// `regiveTemporarySkills` while `RebirthAllow` is on.
pub(crate) fn grant_rebirth_skills(world: &mut World, player: i32) {
    let pool = Pool::of(world, player);
    let selected = validated_skills(world, player, &pool);
    grant_skills(world, player, &pool, &selected);
}

/// The private `grantRebirthSkills`: nothing on a subclass unless
/// `RebirthInheritSkillsToSubclasses`; each skill learned at its pool level.
fn grant_skills(world: &mut World, player: i32, pool: &Pool, selected: &[i32]) {
    let on_subclass = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.class_index > 0);
    if !world.cfg.rebirth.inherit_skills_to_subclasses && on_subclass {
        return;
    }
    for &skill_id in selected {
        let Some(definition) = pool.get(skill_id) else {
            continue;
        };
        let level = skill_level_of(definition);
        if world.data.skill_data.get(skill_id, level).is_some() {
            crate::game_loop::admin::skills::learn_skill(world, player, skill_id, level);
        }
    }
    crate::game_loop::admin::refresh_skill_list(world, player);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `split(",")` drops trailing empties: `"5,"` has one part, no level.
    #[test]
    fn a_pool_entry_reads_as_java_splits_it() {
        assert_eq!(skill_id_of("1086,2,6"), 1086);
        assert_eq!(skill_id_of("1086,"), 0);
        assert_eq!(skill_id_of("x,1"), 0);
        assert_eq!(skill_level_of("1086"), 1);
        assert_eq!(skill_level_of("1086,x"), 1);
        assert_eq!(skill_level_of("1086,3,,"), 3);
        assert_eq!(skill_cost_of("1086,1"), 1);
        assert_eq!(skill_cost_of("1086,1,0"), 1);
        assert_eq!(skill_cost_of("1086,1,-4"), 1);
        assert_eq!(skill_cost_of("1086,1,7"), 7);
        assert_eq!(parse_skill_id("rebirth_resetSkill 1086"), Some(1086));
        assert_eq!(parse_skill_id("rebirth_resetSkill"), None);
        assert_eq!(parse_skill_id("rebirth_resetSkill x"), None);
    }
}
