//! `AdminShowQuests` — `//charquestmenu` and `//setcharquest`.
//!
//! Java's parsing, kept as written: the command is `split(" ")` (so a doubled
//! space is an empty player name), `cmdParams[1]` names the player through
//! `World.getPlayer`, and only a bare command falls back to the GM's player
//! target. No player is `INVALID_TARGET`, for both commands. The mode is
//! `cmdParams[2]` run through Java's sequential `if`s: `0`/`1`/`2` list the
//! quests in that state, `3` lists all of them, a name containing `_` opens
//! its editor, and a fourth word `custom` makes `cmdParams[2]` a quest
//! number. Anything else shows the first menu. A `custom` number that doesn't
//! parse is the `catch (Exception)`'s "There was an error.".
//!
//! `//setcharquest <player> <quest> <var> <value> [<extra>]` needs five words
//! and silently does nothing with fewer. `state COMPLETED` exits the quest
//! (repeatable when `<extra>` is `1`, and the missing `<extra>` throws),
//! `state DELETE` drops it, and `state CREATE` takes a quest **number** and
//! starts it. `state CC` is dead, as in Java: only `CREATE` makes a missing
//! state, so the custom page's "Create & Complete" (a number with no state
//! by that name) is always "Player has not created". Any other var is set, or
//! unset by the value `delete`. Each edit then sends an empty `sendMessage`
//! and opens the quest's editor.
//!
//! Java reads the lists and the editor's vars from `character_quests`. The
//! port keeps the quest states in memory and flushes them, so the lists read
//! the live `Quests` component and show the quests a flush would write,
//! which is every one except a CREATED state with no vars. For the same
//! reason `state DELETE` forgets the quest at once, where Java leaves a
//! quest that wasn't started in memory until the next login.

use std::sync::Arc;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{self, send_message, send_sm_bare_to_client};
use crate::game_loop::quests::QuestScript;
use crate::game_loop::quests::dispatch::with_player_quest;
use crate::model::components::social::Quests;
use crate::model::quest::{QuestState, state};
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Java `_states`, indexed by `QuestState.getState()`.
const STATES: [&str; 3] = ["CREATED", "STARTED", "COMPLETED"];

/// `showQuestMenu`'s `val[0]` modes.
enum Menu {
    /// `var`: the quests whose `<state>` row holds this value.
    Var(&'static str),
    Full,
    Name(String),
    Custom(String),
}

/// Java `command.split(" ")`: trailing empty strings dropped, inner ones kept.
fn java_split(full: &str) -> Vec<&str> {
    let mut params: Vec<&str> = full.split(' ').collect();
    while params.len() > 1 && params.last() == Some(&"") {
        params.pop();
    }
    params
}

pub(super) fn admin_show_quests(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let params = java_split(full);
    let mut menu = None;
    let target = if params.len() > 1 {
        if params.len() > 2 {
            let p = params[2];
            match p {
                "0" => menu = Some(Menu::Var("Start")),
                "1" => menu = Some(Menu::Var("Started")),
                "2" => menu = Some(Menu::Var("Completed")),
                "3" => menu = Some(Menu::Full),
                _ => {}
            }
            if p.contains('_') {
                menu = Some(Menu::Name(p.to_string()));
            }
            if params.len() > 3 && params[3] == "custom" {
                menu = Some(Menu::Custom(p.to_string()));
            }
        }
        crate::game_loop::social::chat::player_by_name(world, params[1])
    } else {
        target::current_player(world, object_id)
    };
    let Some(target) = target else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if full.starts_with("admin_charquestmenu") {
        match menu {
            Some(menu) => show_quest_menu(world, client_id, target, menu),
            None => show_first_quest_menu(world, client_id, target),
        }
    } else if full.starts_with("admin_setcharquest") && params.len() >= 5 {
        let extra = (params.len() == 6).then(|| params[5]);
        set_quest_var(
            world, client_id, full, target, params[2], params[3], params[4], extra,
        );
    }
}

/// `showFirstQuestMenu`.
fn show_first_quest_menu(world: &World, client_id: u32, target: i32) {
    let name = helpers::player_name_or_empty(world, target);
    let button = |label: &str, arg: &str, br: &str| {
        format!(
            "<tr><td>{br}<button value=\"{label}\" action=\"bypass -h admin_charquestmenu {name} {arg}\" width=85 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        )
    };
    let html = format!(
        "<html><body><table width=270><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center>Player: {name}</center></td><td width=45><button value=\"Back\" action=\"bypass admin_admin6\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         Quest Menu for <font color=\"LEVEL\">{name}</font> (ID:{target})<br><center>\
         <table width=250>{}{}{}{}\
         <tr><td><br><br>Manual Edit by Quest number:<br></td></tr>\
         <tr><td><edit var=\"qn\" width=50 height=15><br><button value=\"Edit\" action=\"bypass -h admin_charquestmenu {name} $qn custom\" width=50 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
         </table></center></body></html>",
        button("CREATED", "0", ""),
        button("STARTED", "1", ""),
        button("COMPLETED", "2", ""),
        button("All", "3", "<br>"),
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// The quests a flush writes a `<state>` row for, by name (the `character_quests`
/// rows Java's lists query).
fn stored_quests(world: &World, target: i32) -> Vec<(&String, &QuestState)> {
    let mut entries: Vec<_> = world
        .objects
        .get_component::<Quests>(&target)
        .map(|q| {
            q.0.iter()
                .filter(|(_, qs)| !(qs.state == state::CREATED && qs.vars.is_empty()))
                .collect()
        })
        .unwrap_or_default();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

fn quest_state<'a>(world: &'a World, target: i32, quest: &str) -> Option<&'a QuestState> {
    world.objects.get_component::<Quests>(&target)?.0.get(quest)
}

/// Java `ScriptManager.getQuest(int)`: quests only.
fn quest_by_id(world: &World, id: i32) -> Option<Arc<dyn QuestScript>> {
    world.quests.by_id(id).filter(|q| q.id() > 0)
}

/// The var rows of one quest's editor (`SELECT var,value ... charId=? and
/// name=?` over the primary key, so by var name), with their Set and Del
/// buttons.
fn var_rows(world: &World, target: i32, name: &str, quest: &str) -> String {
    let mut rows = String::new();
    if let Some(qs) = quest_state(world, target, quest) {
        let mut vars: Vec<_> = qs.vars.iter().collect();
        vars.sort_by(|a, b| a.0.cmp(b.0));
        for (var, value) in vars {
            rows.push_str(&format!(
                "<tr><td>{var}</td><td>{value}</td><td><edit var=\"var{var}\" width=80 height=15></td><td><button value=\"Set\" action=\"bypass -h admin_setcharquest {name} {quest} {var} $var{var}\" width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td><button value=\"Del\" action=\"bypass -h admin_setcharquest {name} {quest} {var} delete\" width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
            ));
        }
    }
    rows
}

/// The editor body shared by the `name` and `custom` arms; they differ only
/// in the button width (120 and 100).
fn editor(name: &str, quest: &str, state: &str, rows: &str, width: u32) -> String {
    format!(
        "Character: <font color=\"LEVEL\">{name}</font><br>Quest: <font color=\"LEVEL\">{quest}</font><br>State: <font color=\"LEVEL\">{state}</font><br><br>\
         <center><table width=250><tr><td>Var</td><td>Value</td><td>New Value</td><td>&nbsp;</td></tr>{rows}\
         </table><br><br><table width=250><tr><td>Repeatable quest:</td><td>Unrepeatable quest:</td></tr>\
         <tr><td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 1\" width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 0\" width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
         </table><br><br><font color=\"ff0000\">Delete Quest from DB:</font><br><button value=\"Quest Delete\" action=\"bypass -h admin_setcharquest {name} {quest} state DELETE\" width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         </center></body></html>"
    )
}

/// `showQuestMenu`.
fn show_quest_menu(world: &World, client_id: u32, target: i32, menu: Menu) {
    let name = helpers::player_name_or_empty(world, target);
    let link = |quest: &str| {
        format!(
            "<tr><td><a action=\"bypass -h admin_charquestmenu {name} {quest}\">{quest}</a></td></tr>"
        )
    };
    let mut html = String::from("<html><body>");
    match menu {
        Menu::Full => {
            html.push_str(&format!(
                "<table width=250><tr><td>Full Quest List for <font color=\"LEVEL\">{name}</font> (ID:{target})</td></tr>"
            ));
            for (quest, _) in stored_quests(world, target) {
                html.push_str(&link(quest));
            }
            html.push_str("</table></body></html>");
        }
        Menu::Name(quest) => {
            let st = quest_state(world, target, &quest)
                .map_or("CREATED", |qs| STATES[usize::from(qs.state.min(2))]);
            let rows = var_rows(world, target, &name, &quest);
            html.push_str(&editor(&name, &quest, st, &rows, 120));
        }
        Menu::Var(value) => {
            html.push_str(&format!(
                "Character: <font color=\"LEVEL\">{name}</font><br>Quests with state: <font color=\"LEVEL\">{value}</font><br><table width=250>"
            ));
            for (quest, _) in stored_quests(world, target)
                .into_iter()
                .filter(|(_, qs)| state::name(qs.state) == value)
            {
                html.push_str(&link(quest));
            }
            html.push_str("</table></body></html>");
        }
        Menu::Custom(number) => {
            let Ok(qnumber) = number.parse::<i32>() else {
                send_message(world, client_id, "There was an error.");
                tracing::warn!("AdminShowQuests: For input string: \"{number}\"");
                return;
            };
            match quest_by_id(world, qnumber) {
                None => html.push_str(&format!(
                    "<center><font color=\"ee0000\">Quest with number </font><font color=\"LEVEL\">{qnumber}</font><font color=\"ee0000\"> doesn't exist!</font></center></body></html>"
                )),
                Some(quest) => {
                    let qname = quest.name();
                    match quest_state(world, target, qname) {
                        Some(qs) => {
                            let st = STATES[usize::from(qs.state.min(2))];
                            let rows = var_rows(world, target, &name, qname);
                            html.push_str(&editor(&name, qname, st, &rows, 100));
                        }
                        None => html.push_str(&format!(
                            "Character: <font color=\"LEVEL\">{name}</font><br>Quest: <font color=\"LEVEL\">{qname}</font><br>State: <font color=\"LEVEL\">N/A</font><br><br>\
                             <center>Start this Quest for player:<br>\
                             <button value=\"Create Quest\" action=\"bypass -h admin_setcharquest {name} {qnumber} state CREATE\" width=100 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
                             <font color=\"ee0000\">Only for Unrepeateble quests:</font><br>\
                             <button value=\"Create & Complete\" action=\"bypass -h admin_setcharquest {name} {qnumber} state CC\" width=130 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
                             </center></body></html>"
                        )),
                    }
                }
            }
        }
    }
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `QuestList` + `ExShowQuestMark(questId, cond)` to the edited player, as
/// each `setQuestVar` branch but `COMPLETED` closes.
fn send_journal(world: &World, target: i32, quest_id: i32, cond: i32) {
    let Some(target_cid) = helpers::client_for_player(world, target) else {
        return;
    };
    if let Some(quests) = world.objects.get_component::<Quests>(&target) {
        let list = crate::network::enter_world::quest_list(quests, &world.quests);
        helpers::send_to_client(world, target_cid, list);
    }
    helpers::send_to_client(
        world,
        target_cid,
        crate::network::server_packets::ex_show_quest_mark(quest_id, cond),
    );
}

/// `quest.newQuestState(target)` + `setQuestState`: a fresh CREATED state.
fn new_quest_state(world: &mut World, target: i32, quest: &str) {
    if let Some(quests) = world.objects.get_component_mut::<Quests>(&target) {
        quests.0.insert(quest.to_string(), QuestState::default());
    }
}

/// `ScriptManager.getQuest(Integer.parseInt(val[0]))` for `CREATE` and
/// `CC`: the `NumberFormatException`, or the `NullPointerException` of
/// `newQuestState` on no such quest, ends the handler.
fn quest_for_create(
    world: &World,
    client_id: u32,
    full: &str,
    quest: &str,
) -> Option<Arc<dyn QuestScript>> {
    let Ok(id) = quest.parse::<i32>() else {
        super::handler_nfe(world, client_id, full, quest);
        return None;
    };
    let script = quest_by_id(world, id);
    if script.is_none() {
        super::handler_exception(
            world,
            client_id,
            full,
            "java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.mechanics.script.Quest.newQuestState(org.l2jmobius.gameserver.entity.actor.Player)\" because the return value of \"org.l2jmobius.gameserver.managers.ScriptManager.getQuest(int)\" is null",
        );
    }
    script
}

/// `setQuestVar`.
#[allow(clippy::too_many_arguments)]
fn set_quest_var(
    world: &mut World,
    client_id: u32,
    full: &str,
    target: i32,
    quest: &str,
    var: &str,
    value: &str,
    extra: Option<&str>,
) {
    let mut qname = quest_state(world, target, quest).map(|_| quest.to_string());
    if qname.is_none() && value == "CREATE" {
        let Ok(id) = quest.parse::<i32>() else {
            super::handler_nfe(world, client_id, full, quest);
            return;
        };
        if let Some(script) = quest_by_id(world, id) {
            new_quest_state(world, target, script.name());
            qname = Some(script.name().to_string());
        }
    }
    let Some(mut qname) = qname else {
        send_message(world, client_id, &format!("Player has not created {quest}"));
        return;
    };
    // `qs.getQuest()`: the script by the state's name.
    let Some(script) = world.quests.by_name(&qname) else {
        super::handler_exception(world, client_id, full, "java.lang.NullPointerException");
        return;
    };
    if var == "state" {
        match value {
            "COMPLETED" => {
                let Some(extra) = extra else {
                    super::handler_exception(
                        world,
                        client_id,
                        full,
                        "java.lang.NullPointerException: Cannot invoke \"String.equals(Object)\" because \"val[3]\" is null",
                    );
                    return;
                };
                with_player_quest(world, target, script, |ctx| {
                    ctx.exit_quest(extra == "1", false);
                });
            }
            "DELETE" => {
                let id = script.id();
                with_player_quest(world, target, script, |ctx| ctx.exit_quest(true, false));
                // `Quest.deleteQuestInDb(qs, true)`: every row goes, and with
                // it the in-memory state the flush writes from. A started
                // quest's `exitQuest` dropped its vars; one that wasn't
                // started still reports its cond.
                let cond = world
                    .objects
                    .get_component_mut::<Quests>(&target)
                    .and_then(|q| q.0.remove(&qname))
                    .map_or(0, |qs| qs.cond());
                send_journal(world, target, id, cond);
            }
            "CREATE" | "CC" => {
                let Some(script) = quest_for_create(world, client_id, full, quest) else {
                    return;
                };
                let id = script.id();
                qname = script.name().to_string();
                new_quest_state(world, target, &qname);
                let cond = with_player_quest(world, target, script, |ctx| {
                    if value == "CREATE" {
                        ctx.set_state(state::STARTED);
                        ctx.set_cond_step(1);
                    } else {
                        ctx.exit_quest(false, false);
                    }
                    ctx.cond()
                });
                send_journal(world, target, id, cond);
            }
            _ => {}
        }
    } else {
        let id = script.id();
        let cond = with_player_quest(world, target, script, |ctx| {
            if value == "delete" {
                ctx.unset(var);
            } else {
                ctx.set_var(var, value);
            }
            ctx.cond()
        });
        send_journal(world, target, id, cond);
    }
    send_message(world, client_id, "");
    show_quest_menu(world, client_id, target, Menu::Name(qname));
}
