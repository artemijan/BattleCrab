//! `AdminBuffs`, ported against Java: one if-chain over the raw command
//! ([`admin_buffs`]) in Java's order. `startsWith` arms catch the longer
//! words, so `//getbuffs…` covers `//getbuffs_ps` and `//viewskilleffects…`
//! covers `//viewskilleffects_ps`.
//!
//! Java's quirks, kept as written:
//!
//! - **The caught arms report the exception text**: a missing number is
//!   `"Failed …: null"` (`NoSuchElementException` has no message), a bad one
//!   `"Failed …: For input string: \"x\""`, each followed by the usage line.
//!   `//getbuffs <name> <bad page>` is not caught there, so it is the command
//!   handler's `Exception during execution of  '…'` line instead.
//! - **`//stopbuff` and `//stopallbuffs` on an unknown object answer
//!   nothing.** `//stopbuff` also needs a skill id above 0, and reopens the
//!   window whether or not the target had the skill.
//! - **`//viewskilleffects` on an object that is not a creature** passes the
//!   lookup (`asCreature()` is `null`, not a throw) and fails on the effect
//!   list, so it is the "Failed viewing skill effects: null" pair, while an
//!   unknown id is "Target with object id N not found.".
//! - **`//viewblockedeffects` on a non-creature answers nothing.**
//! - **Every row is painted dark**: the row counter is never incremented.
//! - **A repeated skill keeps the larger of its abnormal time and the first
//!   remaining time** (`Math.max(info.getAbnormalTime(), existing)`).
//! - **`//areacancel` counts the players it stripped**, not the effects, and
//!   skips the GM (`forEachVisibleObjectInRange` never visits the centre).
//!
//! Port choices:
//!
//! - Rows come in buff order, then passives by id; Java's `HashMap` order is
//!   arbitrary.
//! - The passive list is the creature's known passive skills plus its passive
//!   buff entries (grade penalties). An NPC's template passives are not
//!   modelled as entries, so its passive page shows only those entries.
//! - `//viewskilleffects` names each effect by its port variant, which matches
//!   Java's effect class for all but the stat effects: the port folds the
//!   dozens of Java stat classes (`PAtk`, `MaxHp`, …) into one
//!   `StatModifier`, so those rows read `StatModifier`.
//! - Port buffs are always in use (a stacked-out buff is dropped, not kept
//!   idle), so Java's red "not in use" font never shows.
//! - The remaining time of a buff with no duration (`abnormalTime` 0) is 0:
//!   the port keeps no start tick for those, where Java prints the negative
//!   elapsed time.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{self, send_sm_bare_to_client, send_to_client};
use crate::game_loop::npc;
use crate::game_loop::skills::effects::{apply_skill_effects, dispel_all, handle_buff_expire};
use crate::model::components::skills::{Buffs, Reuses, SkillBook};
use crate::model::skill::target::OperateType;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

use super::{send_message, send_sys_message};

/// Java `Integer.parseInt`'s `NumberFormatException` message.
fn nfe(token: &str) -> String {
    format!("For input string: \"{token}\"")
}

/// `st.nextToken()` then `Integer.parseInt`: the message of whichever throws.
fn next_int<'a>(st: &mut impl Iterator<Item = &'a str>) -> Result<i32, String> {
    let token = st.next().ok_or_else(|| "null".to_string())?;
    token.parse().map_err(|_| nfe(token))
}

/// `World.findObject(id).asCreature()`: `Err` is the `findObject` miss (the
/// throw), `Ok(None)` an object that is not a creature.
fn find_creature(world: &World, object_id: i32) -> Result<Option<i32>, ()> {
    if npc::is_creature(world, object_id) {
        Ok(Some(object_id))
    } else if world.objects.contains_id(&object_id) {
        Ok(None)
    } else {
        Err(())
    }
}

fn creature_target(world: &World, gm: i32) -> Option<i32> {
    target::current(world, gm).filter(|t| npc::is_creature(world, *t))
}

/// `GMAudit.logAction`, behind `GMAUDIT`.
fn audit(world: &World, gm: i32, action: &str, target: i32, params: &str) {
    if world.cfg.general.gm_audit {
        let name = crate::game_loop::skills::effects::creature_name(world, target);
        super::moderation::log_action(world, gm, action, &format!("{name} ({target})"), params);
    }
}

/// `AdminBuffs.onCommand`.
pub(super) fn admin_buffs(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split(' ').filter(|s| !s.is_empty());
    let command = st.next().unwrap_or("");
    if full.starts_with("admin_buff") {
        buff(world, client_id, gm, &mut st);
    } else if full.starts_with("admin_getbuffs") {
        let passive = command.ends_with("_ps");
        if let Some(token) = st.next() {
            let target = super::find_online_player(world, token).or_else(|| {
                token
                    .parse::<i32>()
                    .ok()
                    .filter(|oid| npc::is_creature(world, *oid))
            });
            let Some(target) = target else {
                send_sys_message(
                    world,
                    client_id,
                    &format!("No online player or creature matches {token}."),
                );
                return;
            };
            let page = match st.next() {
                None => 0,
                Some(p) => match p.parse() {
                    Ok(page) => page,
                    Err(_) => {
                        send_message(
                            world,
                            client_id,
                            &format!(
                                "Exception during execution of  '{full}': java.lang.NumberFormatException: {}",
                                nfe(p)
                            ),
                        );
                        return;
                    }
                },
            };
            show_buffs(world, client_id, gm, target, page, passive);
        } else if let Some(target) = creature_target(world, gm) {
            show_buffs(world, client_id, gm, target, 0, passive);
        } else {
            send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        }
    } else if full.starts_with("admin_stopbuff") {
        let parsed = next_int(&mut st).and_then(|oid| Ok((oid, next_int(&mut st)?)));
        match parsed {
            Ok((oid, skill_id)) => remove_buff(world, client_id, gm, oid, skill_id),
            Err(e) => {
                send_sys_message(world, client_id, &format!("Failed removing effect: {e}"));
                send_sys_message(world, client_id, "Usage: //stopbuff <objectId> <skillId>");
            }
        }
    } else if full.starts_with("admin_stopallbuffs") {
        match next_int(&mut st) {
            Ok(oid) => remove_all_buffs(world, client_id, gm, oid),
            Err(e) => {
                send_sys_message(
                    world,
                    client_id,
                    &format!("Failed removing all effects: {e}"),
                );
                send_sys_message(world, client_id, "Usage: //stopallbuffs <objectId>");
            }
        }
    } else if full.starts_with("admin_viewblockedeffects") {
        match next_int(&mut st) {
            Ok(oid) => view_blocked_effects(world, client_id, gm, oid),
            Err(e) => {
                send_sys_message(
                    world,
                    client_id,
                    &format!("Failed viewing blocked effects: {e}"),
                );
                send_sys_message(world, client_id, "Usage: //viewblockedeffects <objectId>");
            }
        }
    } else if full.starts_with("admin_viewskilleffects") {
        let parsed = (|| {
            let oid = next_int(&mut st)?;
            let skill_id = next_int(&mut st)?;
            let level = next_int(&mut st)?;
            let page = match st.next() {
                Some(p) => p.parse().map_err(|_| nfe(p))?,
                None => 0,
            };
            Ok::<_, String>((oid, skill_id, level, page))
        })();
        let result = parsed.and_then(|(oid, skill_id, level, page)| {
            let passive = full.contains("_ps");
            view_skill_effects(world, client_id, oid, skill_id, level, page, passive)
        });
        if let Err(e) = result {
            send_sys_message(
                world,
                client_id,
                &format!("Failed viewing skill effects: {e}"),
            );
            send_sys_message(
                world,
                client_id,
                "Usage: //viewskilleffects <objectId skillId skillLevel>",
            );
        }
    } else if full.starts_with("admin_areacancel") {
        let Some(val) = st.next() else {
            send_sys_message(world, client_id, "Usage: //areacancel <radius>");
            return;
        };
        let Ok(radius) = val.parse::<i32>() else {
            send_sys_message(world, client_id, "Invalid radius value.");
            return;
        };
        let players = super::creatures_in_range(world, gm, radius, true, false);
        for &oid in &players {
            dispel_all(world, oid);
        }
        send_sys_message(
            world,
            client_id,
            &format!(
                "Effects canceled for {} player(s) within radius {radius}",
                players.len()
            ),
        );
    } else if full.starts_with("admin_removereuse") {
        remove_reuse(world, client_id, gm, st.next());
    } else if full.starts_with("admin_switch_gm_buffs") {
        let cfg = &world.data.gm;
        if cfg.give_special_skills != cfg.give_special_aura_skills {
            let to_aura = world
                .objects
                .get_component::<SkillBook>(&gm)
                .is_some_and(|b| b.0.contains_key(&7041));
            switch_skills(world, gm, to_aura);
            super::refresh_skill_list(world, gm);
            send_sys_message(
                world,
                client_id,
                &format!(
                    "You have succefully changed to target {} special skills.",
                    if to_aura { "aura" } else { "one" }
                ),
            );
        } else {
            send_sys_message(world, client_id, "There is nothing to switch.");
        }
    }
}

/// `//buff <skillId> [skillLevel]` on the selected creature.
fn buff<'a>(world: &mut World, client_id: u32, gm: i32, st: &mut impl Iterator<Item = &'a str>) {
    let Some(target) = creature_target(world, gm) else {
        send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        return;
    };
    let Some(id_token) = st.next() else {
        send_sys_message(world, client_id, "Skill Id and level are not specified.");
        send_sys_message(world, client_id, "Usage: //buff <skillId> <skillLevel>");
        return;
    };
    let parsed = id_token
        .parse::<i32>()
        .map_err(|_| nfe(id_token))
        .and_then(|id| {
            let level = match st.next() {
                Some(t) => t.parse::<i32>().map_err(|_| nfe(t))?,
                None => world.data.skill_data.max_level(id),
            };
            Ok((id, level))
        });
    let (skill_id, skill_level) = match parsed {
        Ok(v) => v,
        Err(e) => {
            send_sys_message(world, client_id, &format!("Failed buffing: {e}"));
            send_sys_message(world, client_id, "Usage: //buff <skillId> <skillLevel>");
            return;
        }
    };
    let Some(skill) = world.data.skill_data.get(skill_id, skill_level).cloned() else {
        send_sys_message(
            world,
            client_id,
            &format!("Skill with id: {skill_id}, level: {skill_level} not found."),
        );
        return;
    };
    send_sys_message(
        world,
        client_id,
        &format!("Admin buffing {} ({skill_id},{skill_level})", skill.name),
    );
    apply_skill_effects(world, gm, target, &skill);
}

/// `BuffInfo.getTime()`: the abnormal time less the whole seconds elapsed.
fn remaining_seconds(world: &World, b: &crate::model::skill::active_buff::ActiveBuff) -> i32 {
    if b.abnormal_time <= 0 {
        return b.abnormal_time;
    }
    let total = i64::from(b.abnormal_time) * 10;
    let left = b.expires_at_tick as i64 - world.tick as i64;
    let elapsed = (total - left).max(0);
    b.abnormal_time - (elapsed / 10) as i32
}

/// One skill row of the window: `(id, level, abnormal time)`, the time
/// standing in for Java's `Map<Skill, Integer>` value.
fn listed_skills(world: &World, target: i32, passive: bool) -> Vec<(i32, i32, i32)> {
    let mut out: Vec<(i32, i32, i32)> = Vec::new();
    let mut put = |id: i32, level: i32, time: i32, abnormal_time: i32| {
        if let Some(e) = out.iter_mut().find(|e| e.0 == id && e.1 == level) {
            e.2 = abnormal_time.max(e.2);
        } else {
            out.push((id, level, time));
        }
    };
    if let Some(buffs) = world.objects.get_component::<Buffs>(&target) {
        for b in buffs.0.iter().filter(|b| b.passive == passive) {
            put(
                b.skill_id,
                b.skill_level,
                remaining_seconds(world, b),
                b.abnormal_time,
            );
        }
    }
    if passive && let Some(book) = world.objects.get_component::<SkillBook>(&target) {
        let mut known: Vec<(i32, i32)> = book
            .0
            .iter()
            .map(|(&id, &level)| (id, level))
            .filter(|&(id, level)| {
                world
                    .data
                    .skill_data
                    .get(id, level)
                    .is_some_and(|s| s.operate_type == OperateType::Passive)
            })
            .collect();
        known.sort_unstable();
        for (id, level) in known {
            put(id, level, 0, 0);
        }
    }
    out
}

/// `AdminBuffs.showBuffs`: `getbuff_skills.htm`.
fn show_buffs(world: &World, client_id: u32, gm: i32, target: i32, page: i32, passive: bool) {
    let skills = listed_skills(world, target, passive);
    let page_link = format!(
        "bypass admin_getbuffs{}{target}",
        if passive { "_ps " } else { " " }
    );
    let (range, pager, pages) = super::skills::page_of(&skills, page, &page_link);
    let mut sb = String::new();
    for &(id, level, time) in &skills[range] {
        let Some(skill) = world.data.skill_data.get(id, level) else {
            continue;
        };
        let is_passive = skill.operate_type == OperateType::Passive;
        sb.push_str("<table width=\"295\" bgcolor=\"000000\">");
        sb.push_str("<tr><td height=40 width=40><img src=\"");
        sb.push_str(&skill.icon);
        sb.push_str("\" width=32 height=32></td><td width=");
        sb.push_str(if is_passive { "850" } else { "650" });
        sb.push_str("><font color=\"B09878\">");
        sb.push_str(if passive {
            "<a action=\"bypass admin_viewskilleffects_ps "
        } else {
            "<a action=\"bypass admin_viewskilleffects "
        });
        sb.push_str(&format!("{target} {id} {level}\">{}", skill.name));
        if !skill.name.contains("Lv") && !skill.name.contains("Level") {
            sb.push_str(&format!(" Lv. {level}"));
        }
        sb.push_str(&format!(" ({id})</a></font></td><td fixwidth="));
        sb.push_str(if is_passive { "1" } else { "200" });
        sb.push_str(" height=32 valign=\"center\" align=\"center\">");
        if !is_passive {
            if skill.operate_type == OperateType::Toggle {
                sb.push('T');
            } else {
                sb.push_str(&format!("{time}s"));
            }
        }
        sb.push_str(&format!(
            "</td><td><table><tr><td height=5></td></tr><tr><td fixwidth=360><button value=\"X\" action=\"bypass admin_stopbuff {target} {id}\" width=30 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table></td></tr></table><img src=\"L2UI.SquareGray\" width=295 height=1>"
        ));
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    let name = crate::game_loop::skills::effects::creature_name(world, target);
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "getbuff_skills.htm",
        &[
            ("pages", pages_html),
            (
                "buffsText",
                if passive {
                    "Hide Passives"
                } else {
                    "Show Passives"
                }
                .into(),
            ),
            ("passives", if passive { "" } else { "_ps" }.into()),
            ("targetName", name),
            ("targetObjId", target.to_string()),
            ("buffs", sb),
            ("skillSize", skills.len().to_string()),
        ],
    );
    audit(world, gm, "getbuffs", target, "");
}

/// Java `effect.getClass().getSimpleName()`, as near as the port has it: the
/// effect's variant name.
fn effect_name(effect: &crate::model::skill::effects::SkillEffect) -> String {
    let debug = format!("{effect:?}");
    debug
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_string()
}

/// `AdminBuffs.viewSkillEffects`: `getbuff_effects.htm`. `Err` is a throw
/// for the caller's catch.
fn view_skill_effects(
    world: &World,
    client_id: u32,
    object_id: i32,
    skill_id: i32,
    skill_level: i32,
    page: i32,
    passive: bool,
) -> Result<(), String> {
    let target = match find_creature(world, object_id) {
        Err(()) => {
            send_sys_message(
                world,
                client_id,
                &format!("Target with object id {object_id} not found."),
            );
            return Ok(());
        }
        Ok(None) => return Err("null".into()),
        Ok(Some(t)) => t,
    };
    // The matching infos, each with its time.
    let infos: Vec<i32> = listed_skills(world, target, passive)
        .into_iter()
        .filter(|&(id, level, _)| id == skill_id && level == skill_level)
        .map(|(_, _, time)| time)
        .collect();
    let skill = world.data.skill_data.get(skill_id, skill_level);
    let effects = skill.map(|s| s.effects.as_slice()).unwrap_or_default();
    let count = infos.len() * effects.len();
    let page_link = format!(
        "bypass admin_viewskilleffects{}{object_id} {skill_id} {skill_level}",
        if passive { "_ps " } else { " " }
    );
    let (range, pager, pages) = super::skills::page_of(&infos, page, &page_link);
    let mut sb = String::new();
    if let Some(skill) = skill {
        for &time in &infos[range] {
            for effect in effects {
                sb.push_str("<table width=\"295\" bgcolor=\"000000\">");
                sb.push_str(&format!(
                    "<tr><td width=750>{} Lv. {skill_level} ({})",
                    skill.name,
                    effect_name(effect)
                ));
                sb.push_str("</td><td width=180><center>");
                if skill.operate_type == OperateType::Toggle {
                    sb.push('T');
                } else if skill.operate_type == OperateType::Passive {
                    sb.push('P');
                } else {
                    sb.push_str(&format!("{time}s"));
                }
                sb.push_str(&format!(
                    "</center></td><td width=200><button value=\"X\" action=\"bypass admin_stopbuff {object_id} {skill_id}\" width=30 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>"
                ));
                sb.push_str("<img src=\"L2UI.SquareGray\" width=295 height=1>");
            }
        }
    }
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    let name = crate::game_loop::skills::effects::creature_name(world, target);
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "getbuff_effects.htm",
        &[
            ("pages", pages_html),
            (
                "buffsText",
                if passive {
                    "Hide Passives"
                } else {
                    "Show Passives"
                }
                .into(),
            ),
            ("passives", if passive { "" } else { "_ps" }.into()),
            ("targetName", name),
            ("targetObjId", target.to_string()),
            ("buffs", sb),
            ("effectSize", count.to_string()),
        ],
    );
    Ok(())
}

/// `AdminBuffs.removeBuff`.
fn remove_buff(world: &mut World, client_id: u32, gm: i32, object_id: i32, skill_id: i32) {
    let Ok(Some(target)) = find_creature(world, object_id) else {
        return;
    };
    if skill_id <= 0 {
        return;
    }
    if crate::game_loop::skills::abnormal::has_buff(world, target, skill_id) {
        handle_buff_expire(world, target, skill_id);
        let name = crate::game_loop::skills::effects::creature_name(world, target);
        send_sys_message(
            world,
            client_id,
            &format!("Removed skill ID: {skill_id} effects from {name} ({object_id})."),
        );
    }
    show_buffs(world, client_id, gm, target, 0, false);
    audit(world, gm, "stopbuff", target, &skill_id.to_string());
}

/// `AdminBuffs.removeAllBuffs`: `Creature.stopAllEffects()`.
fn remove_all_buffs(world: &mut World, client_id: u32, gm: i32, object_id: i32) {
    let Ok(Some(target)) = find_creature(world, object_id) else {
        return;
    };
    dispel_all(world, target);
    let name = crate::game_loop::skills::effects::creature_name(world, target);
    send_sys_message(
        world,
        client_id,
        &format!("Removed all effects from {name} ({object_id})"),
    );
    show_buffs(world, client_id, gm, target, 0, false);
    audit(world, gm, "stopallbuffs", target, "");
}

/// `AdminBuffs.viewBlockedEffects`: an inline page of the blocked abnormal
/// types.
fn view_blocked_effects(world: &World, client_id: u32, gm: i32, object_id: i32) {
    let target = match find_creature(world, object_id) {
        Err(()) => {
            send_sys_message(
                world,
                client_id,
                &format!("Target with object id {object_id} not found."),
            );
            return;
        }
        Ok(None) => return,
        Ok(Some(t)) => t,
    };
    let mut blocked: Vec<String> = Vec::new();
    if let Some(buffs) = world.objects.get_component::<Buffs>(&target) {
        for slot in buffs.0.iter().flat_map(|b| b.blocked_abnormals.iter()) {
            if !blocked.contains(slot) {
                blocked.push(slot.clone());
            }
        }
    }
    let name = crate::game_loop::skills::effects::creature_name(world, target);
    let mut html = String::from(
        "<html><table width=\"100%\"><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center><font color=\"LEVEL\">Blocked effects of ",
    );
    html.push_str(&name);
    html.push_str(&format!(
        "</font></td><td width=45><button value=\"Back\" action=\"bypass admin_getbuffs {object_id}\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>"
    ));
    if !blocked.is_empty() {
        html.push_str("<br>Blocked buff slots: ");
        for slot in &blocked {
            html.push_str("<br>");
            html.push_str(slot);
        }
    }
    html.push_str("</html>");
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &html),
    );
    audit(world, gm, "viewblockedeffects", target, "");
}

/// `//removereuse [name]`.
fn remove_reuse(world: &mut World, client_id: u32, gm: i32, name: Option<&str>) {
    let player = match name {
        Some(name) => match super::find_online_player(world, name) {
            Some(p) => p,
            None => {
                send_sys_message(
                    world,
                    client_id,
                    &format!("The player {name} is not online."),
                );
                return;
            }
        },
        None => match target::current_player(world, gm) {
            Some(p) => p,
            None => {
                send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
                return;
            }
        },
    };
    if let Some(reuses) = world.objects.get_component_mut::<Reuses>(&player) {
        reuses.0.clear();
    }
    if let Some(cid) = helpers::client_for_player(world, player)
        && let Some(reuses) = world.objects.get_component::<Reuses>(&player)
    {
        send_to_client(
            world,
            cid,
            server_packets::skill_cool_time(reuses, world.tick),
        );
    }
    let name = helpers::player_name_or_empty(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("Skill reuse was removed from {name}."),
    );
}

/// `AdminBuffs.switchSkills`: drop one GM tree, then
/// `SkillTreeData.addSkills(gm, toAuraSkills)`. Neither is saved (the flush
/// filters GM skills).
fn switch_skills(world: &mut World, gm: i32, to_aura: bool) {
    let removed: Vec<(i32, i32)> = world.data.skill_trees.gm_skills(!to_aura).to_vec();
    for (id, _) in removed {
        super::skills::forget_skill(world, gm, id);
    }
    let added: Vec<(i32, i32)> = world.data.skill_trees.gm_skills(to_aura).to_vec();
    for (id, level) in added {
        super::skills::learn_skill(world, gm, id, level);
    }
}
