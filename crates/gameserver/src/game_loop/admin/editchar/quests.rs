use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::helpers;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use data::model::components;
use std::fmt::Write as _;

use crate::game_loop::combat::target;
use crate::game_loop::world::World;
use network::server_packets::sm_ids;

fn quest_target(world: &World, object_id: i32, args: &[&str]) -> Option<i32> {
    match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    }
}

fn state_label(state: u8) -> &'static str {
    match state {
        data::model::quest::state::STARTED => "STARTED",
        data::model::quest::state::COMPLETED => "COMPLETED",
        _ => "CREATED",
    }
}

pub(in crate::game_loop::admin) fn admin_charquestmenu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = quest_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = helpers::player_name_or_empty(world, target);
    let mode = args.get(1).copied();
    let custom = args.get(2).is_some_and(|a| *a == "custom");
    let html = match mode {
        Some(m) if custom => {
            if let Ok(number) = m.parse::<i32>() {
                quest_by_number(world, target, &name, number)
            } else {
                send_message(world, client_id, "There was an error.");
                return;
            }
        }
        Some("0") => quest_state_list(
            world,
            target,
            &name,
            Some(data::model::quest::state::CREATED),
        ),
        Some("1") => quest_state_list(
            world,
            target,
            &name,
            Some(data::model::quest::state::STARTED),
        ),
        Some("2") => quest_state_list(
            world,
            target,
            &name,
            Some(data::model::quest::state::COMPLETED),
        ),
        Some("3") => quest_state_list(world, target, &name, None),
        Some(quest) if quest.contains('_') => quest_editor(world, target, &name, quest),
        _ => quest_first_menu(&name, target),
    };
    crate::game_loop::admin::menu::send_admin_html_content(world, client_id, &html);
}

fn quest_first_menu(name: &str, target: i32) -> String {
    let button = |label: &str, arg: &str| {
        format!(
            "<tr><td><button value=\"{label}\" action=\"bypass -h admin_charquestmenu {name} {arg}\" \
             width=85 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        )
    };
    format!(
        "<html><body>\
         <table width=270>\
         <tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td width=180><center>Player: {name}</center></td>\
         <td width=45><button value=\"Back\" action=\"bypass admin_admin6\" width=45 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         Quest Menu for <font color=\"LEVEL\">{name}</font> (ID:{target})<br><center>\
         <table width=250>{created}{started}{completed}{all}\
         <tr><td><br><br>Manual Edit by Quest number:<br></td></tr>\
         <tr><td><edit var=\"qn\" width=50 height=15><br>\
         <button value=\"Edit\" action=\"bypass -h admin_charquestmenu {name} $qn custom\" width=50 \
         height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>\
         </table></center></body></html>",
        created = button("CREATED", "0"),
        started = button("STARTED", "1"),
        completed = button("COMPLETED", "2"),
        all = button("All", "3"),
    )
}

fn quest_state_list(world: &World, target: i32, name: &str, state: Option<u8>) -> String {
    let mut rows = String::new();
    if let Some(q) = world
        .objects
        .get_component::<components::social::Quests>(&target)
    {
        let mut entries: Vec<_> =
            q.0.iter()
                .filter(|(_, st)| state.is_none_or(|want| st.state == want))
                .collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (quest, _) in entries {
            let _ = write!(
                rows,
                "<tr><td><a action=\"bypass -h admin_charquestmenu {name} {quest}\">{quest}</a></td></tr>"
            );
        }
    }
    let header = match state {
        None => format!(
            "<table width=250><tr><td>Full Quest List for <font color=\"LEVEL\">{name}</font> \
             (ID:{target})</td></tr>"
        ),
        Some(s) => format!(
            "Character: <font color=\"LEVEL\">{name}</font><br>Quests with state: \
             <font color=\"LEVEL\">{}</font><br><table width=250>",
            data::model::quest::state::name(s)
        ),
    };
    format!("<html><body>{header}{rows}</table></body></html>")
}

fn quest_editor(world: &World, target: i32, name: &str, quest: &str) -> String {
    let st = world
        .objects
        .get_component::<components::social::Quests>(&target)
        .and_then(|q| q.0.get(quest).cloned());
    quest_editor_page(name, quest, st.as_ref(), 120)
}

fn quest_editor_page(
    name: &str,
    quest: &str,
    st: Option<&data::model::quest::QuestState>,
    width: i32,
) -> String {
    let state = st.map_or("CREATED", |s| state_label(s.state));
    let rows = quest_var_rows(st, name, quest);
    format!(
        "<html><body>\
         Character: <font color=\"LEVEL\">{name}</font><br>\
         Quest: <font color=\"LEVEL\">{quest}</font><br>\
         State: <font color=\"LEVEL\">{state}</font><br><br>\
         <center><table width=250>\
         <tr><td>Var</td><td>Value</td><td>New Value</td><td>&nbsp;</td></tr>{rows}{}",
        quest_editor_buttons(name, quest, width)
    )
}

fn quest_var_rows(st: Option<&data::model::quest::QuestState>, name: &str, quest: &str) -> String {
    let mut rows = String::new();
    if let Some(st) = st {
        let mut vars: Vec<_> = st.vars.iter().collect();
        vars.sort_by(|a, b| a.0.cmp(b.0));
        for (var, value) in vars {
            let _ = write!(
                rows,
                "<tr><td>{var}</td><td>{value}</td>\
                 <td><edit var=\"var{var}\" width=80 height=15></td>\
                 <td><button value=\"Set\" action=\"bypass -h admin_setcharquest {name} {quest} {var} $var{var}\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
                 <td><button value=\"Del\" action=\"bypass -h admin_setcharquest {name} {quest} {var} delete\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
            );
        }
    }
    rows
}

fn quest_editor_buttons(name: &str, quest: &str, width: i32) -> String {
    format!(
        "</table>\
         <br><br><table width=250>\
         <tr><td>Repeatable quest:</td><td>Unrepeatable quest:</td></tr>\
         <tr><td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 1\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 0\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         <br><br><font color=\"ff0000\">Delete Quest from DB:</font><br>\
         <button value=\"Quest Delete\" action=\"bypass -h admin_setcharquest {name} {quest} state DELETE\" \
         width={width} height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         </center></body></html>"
    )
}

fn quest_by_number(world: &World, target: i32, name: &str, number: i32) -> String {
    let Some(script) = world.quests.by_id(number) else {
        return format!(
            "<html><body><center><font color=\"ee0000\">Quest with number </font><font color=\"LEVEL\">{number}</font>\
             <font color=\"ee0000\"> doesn't exist!</font></center></body></html>"
        );
    };
    let quest = script.name();
    let st = world
        .objects
        .get_component::<components::social::Quests>(&target)
        .and_then(|q| q.0.get(quest).cloned());
    let Some(st) = st else {
        return format!(
            "<html><body>Character: <font color=\"LEVEL\">{name}</font><br>Quest: <font color=\"LEVEL\">{quest}</font><br>\
             State: <font color=\"LEVEL\">N/A</font><br><br><center>Start this Quest for player:<br>\
             <button value=\"Create Quest\" action=\"bypass -h admin_setcharquest {name} {number} state CREATE\" \
             width=100 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
             <font color=\"ee0000\">Only for Unrepeateble quests:</font><br>\
             <button value=\"Create & Complete\" action=\"bypass -h admin_setcharquest {name} {number} state CC\" \
             width=130 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br><br>\
             </center></body></html>"
        );
    };
    quest_editor_page(name, quest, Some(&st), 100)
}

pub(in crate::game_loop::admin) fn admin_setcharquest(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(target) = quest_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let [_, quest, var, value, rest @ ..] = args else {
        return;
    };
    let flag = match rest {
        [flag] => Some(*flag),
        _ => None,
    };
    let full = format!("admin_setcharquest {}", args.join(" "));
    let target_cid = helpers::client_for_player(world, target).unwrap_or(0);
    let edited = if *var == "state" && matches!(*value, "CREATE" | "CC") {
        let Ok(number) = quest.parse::<i32>() else {
            crate::game_loop::admin::grand_boss::exec_exception_nfe(
                world,
                client_id,
                "admin_setcharquest",
                args,
                quest,
            );
            return;
        };
        let Some(script) = world.quests.by_id(number) else {
            exec_exception_npe(world, client_id, &full);
            return;
        };
        let quest_name = script.name();
        if let Some(quests) = world
            .objects
            .get_component_mut::<components::social::Quests>(&target)
        {
            quests.0.remove(quest_name);
        }
        let mut ctx =
            crate::game_loop::quests::QuestCtx::outside_event(world, target_cid, target, script);
        ctx.ensure_qs();
        if *value == "CREATE" {
            ctx.set_state(data::model::quest::state::STARTED);
            ctx.set_cond(1, false);
        } else {
            ctx.set_state(data::model::quest::state::COMPLETED);
        }
        refresh_quest_journal(world, target, quest_name);
        quest_name.to_string()
    } else {
        let has_state = world
            .objects
            .get_component::<components::social::Quests>(&target)
            .is_some_and(|q| q.0.contains_key(*quest));
        let Some(script) = world.quests.by_name(quest).filter(|_| has_state) else {
            exec_exception_npe(world, client_id, &full);
            return;
        };
        let mut ctx =
            crate::game_loop::quests::QuestCtx::outside_event(world, target_cid, target, script);
        match (*var, *value) {
            ("state", "COMPLETED") => {
                let Some(flag) = flag else {
                    exec_exception_npe(world, client_id, &full);
                    return;
                };
                let kind = if flag == "1" {
                    crate::game_loop::quests::QuestType::Repeatable
                } else {
                    crate::game_loop::quests::QuestType::OneTime
                };
                ctx.exit_quest_type(kind, false);
            }
            ("state", "DELETE") => {
                ctx.exit_quest(true, false);
                if let Some(quests) = world
                    .objects
                    .get_component_mut::<components::social::Quests>(&target)
                {
                    quests.0.remove(*quest);
                }
                refresh_quest_journal(world, target, quest);
            }
            ("state", _) => {}
            (_, "delete") => {
                ctx.unset(var);
                refresh_quest_journal(world, target, quest);
            }
            _ => {
                ctx.set_var(var, *value);
                refresh_quest_journal(world, target, quest);
            }
        }
        quest.to_string()
    };
    send_message(world, client_id, "");
    let name = helpers::player_name_or_empty(world, target);
    let html = quest_editor(world, target, &name, &edited);
    crate::game_loop::admin::menu::send_admin_html_content(world, client_id, &html);
}

fn exec_exception_npe(world: &World, client_id: u32, full: &str) {
    send_message(
        world,
        client_id,
        &format!("Exception during execution of  '{full}': java.lang.NullPointerException"),
    );
}

/// Without `QuestList` and `ExShowQuestMark` the client's journal shows the old
/// step until relog.
fn refresh_quest_journal(world: &mut World, target: i32, quest: &str) {
    let Some(target_cid) = helpers::client_for_player(world, target) else {
        return;
    };
    let Some(quests) = world
        .objects
        .get_component::<components::social::Quests>(&target)
    else {
        return;
    };
    let list = network::enter_world::quest_list(quests, |name| world.quests.quest_id(name));
    // The mark is skipped for a custom quest (id 0) and while the cond is 0.
    let cond = quests
        .0
        .get(quest)
        .map_or(0, data::model::quest::QuestState::cond);
    let mark = world
        .quests
        .quest_id(quest)
        .filter(|&id| id > 0 && cond > 0)
        .map(|id| network::server_packets::ex_show_quest_mark(id, cond));
    helpers::send_to_client(world, target_cid, list);
    if let Some(mark) = mark {
        helpers::send_to_client(world, target_cid, mark);
    }
}
