//! `AdminShowQuests`' `//charquestmenu` and `//setcharquest`.

use crate::game_loop::admin::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{self, send_sm_bare_to_client, send_sys_message};
use crate::model::Player;
use crate::model::components;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// Resolve `[name]`-or-target to a player for the quest commands.
fn quest_target(world: &World, object_id: i32, args: &[&str]) -> Option<i32> {
    args.first()
        .and_then(|name| find_online_player(world, name))
        .or_else(|| target::current_player(world, object_id))
        .or(Some(object_id).filter(|oid| world.objects.has_component::<Player>(oid)))
}

/// `AdminShowQuests`' `//charquestmenu` — **three pages**, not one table.
///
/// Java's flow, and now this one:
///
/// * `//charquestmenu <player>` — the menu: Main/Back, then CREATED / STARTED /
///   COMPLETED / All buttons and a "by quest number" edit box.
/// * `//charquestmenu <player> 0|1|2` — the quests in that state, each a link;
///   `3` is the full list.
/// * `//charquestmenu <player> <quest_name>` — the editor for one quest: its
///   state, every var with its own Set/Del buttons, the two "Quest Complete"
///   buttons (repeatable and not) and a delete.
///
/// Java tells the modes apart by the argument: `0`/`1`/`2`/`3` are numbers, and
/// anything containing `_` is a quest name (every quest here is
/// `Q00623_TheFinestFood`-shaped). This used to render a single flat table of
/// every quest with no buttons and no navigation — none of the pages above,
/// which is what "looks broken" meant (GitHub #9).
///
/// The data comes from the live `Quests` component rather than Java's
/// `character_quests` query, so an unsaved change shows immediately.
pub(super) fn admin_charquestmenu(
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
    // `args[0]` is the player name when one was typed; the mode selector is the
    // argument after it, exactly as Java reads `cmdParams[2]`.
    let mode = if args
        .first()
        .is_some_and(|a| find_online_player(world, a).is_some())
    {
        args.get(1)
    } else {
        args.first()
    };
    let html = match mode.copied() {
        None => quest_first_menu(&name, target),
        Some("0") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::CREATED),
        ),
        Some("1") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::STARTED),
        ),
        Some("2") => quest_state_list(
            world,
            target,
            &name,
            Some(crate::model::quest::state::COMPLETED),
        ),
        Some("3") => quest_state_list(world, target, &name, None),
        Some(quest) => quest_editor(world, target, &name, quest),
    };
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `showFirstQuestMenu` — the landing page.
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

/// `showQuestMenu`'s `var` and `full` arms — the quests in one state, or all of
/// them, each linking to its editor.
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
            rows.push_str(&format!(
                "<tr><td><a action=\"bypass -h admin_charquestmenu {name} {quest}\">{quest}</a></td></tr>"
            ));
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
            crate::model::quest::state::name(s)
        ),
    };
    format!("<html><body>{header}{rows}</table></body></html>")
}

/// `showQuestMenu`'s `name` arm — the per-quest editor.
fn quest_editor(world: &World, target: i32, name: &str, quest: &str) -> String {
    let st = world
        .objects
        .get_component::<components::social::Quests>(&target)
        .and_then(|q| q.0.get(quest).cloned());
    let state = st.as_ref().map_or("CREATED".to_string(), |s| {
        crate::model::quest::state::name(s.state).to_uppercase()
    });
    let mut rows = String::new();
    if let Some(st) = &st {
        let mut vars: Vec<_> = st.vars.iter().collect();
        vars.sort_by(|a, b| a.0.cmp(b.0));
        for (var, value) in vars {
            rows.push_str(&format!(
                "<tr><td>{var}</td><td>{value}</td>\
                 <td><edit var=\"var{var}\" width=80 height=15></td>\
                 <td><button value=\"Set\" action=\"bypass -h admin_setcharquest {name} {quest} {var} $var{var}\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
                 <td><button value=\"Del\" action=\"bypass -h admin_setcharquest {name} {quest} {var} delete\" \
                 width=30 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
            ));
        }
    }
    format!(
        "<html><body>\
         Character: <font color=\"LEVEL\">{name}</font><br>\
         Quest: <font color=\"LEVEL\">{quest}</font><br>\
         State: <font color=\"LEVEL\">{state}</font><br><br>\
         <center><table width=250>\
         <tr><td>Var</td><td>Value</td><td>New Value</td><td>&nbsp;</td></tr>{rows}</table>\
         <br><br><table width=250>\
         <tr><td>Repeatable quest:</td><td>Unrepeatable quest:</td></tr>\
         <tr><td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 1\" \
         width=120 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td><button value=\"Quest Complete\" action=\"bypass -h admin_setcharquest {name} {quest} state COMPLETED 0\" \
         width=120 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table>\
         <br><br><font color=\"ff0000\">Delete Quest from DB:</font><br>\
         <button value=\"Quest Delete\" action=\"bypass -h admin_setcharquest {name} {quest} state DELETE\" \
         width=120 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">\
         </center></body></html>"
    )
}

/// `//setcharquest <player> <quest> <var> <value>` — set a quest variable on
/// the target; var `state` sets the state (`CREATED|STARTED|COMPLETED`), and
/// value `DELETE` with var `state` removes the quest state entirely (Java
/// `AdminShowQuests`' edit branch).
pub(super) fn admin_setcharquest(world: &mut World, client_id: u32, args: &[&str]) {
    let (Some(&name), Some(&quest), Some(&var), Some(&value)) =
        (args.first(), args.get(1), args.get(2), args.get(3))
    else {
        send_sys_message(
            world,
            client_id,
            "Usage: //setcharquest <player> <quest> <var> <value>",
        );
        return;
    };
    let Some(target) = find_online_player(world, name) else {
        send_sys_message(world, client_id, &format!("Player '{name}' is not online."));
        return;
    };
    let Some(quests) = world
        .objects
        .get_component_mut::<components::social::Quests>(&target)
    else {
        return;
    };
    if var == "state" && value.eq_ignore_ascii_case("DELETE") {
        quests.0.remove(quest);
        refresh_quest_journal(world, target, quest);
        send_sys_message(world, client_id, &format!("Quest {quest} state removed."));
        return;
    }
    let st = quests.0.entry(quest.to_string()).or_default();
    if var == "state" {
        st.state = match value.to_ascii_uppercase().as_str() {
            "CREATED" => crate::model::quest::state::CREATED,
            "STARTED" => crate::model::quest::state::STARTED,
            "COMPLETED" => crate::model::quest::state::COMPLETED,
            _ => {
                send_sys_message(
                    world,
                    client_id,
                    "State must be CREATED, STARTED, COMPLETED or DELETE.",
                );
                return;
            }
        };
    } else {
        st.vars.insert(var.to_string(), value.to_string());
    }
    refresh_quest_journal(world, target, quest);
    send_sys_message(
        world,
        client_id,
        &format!("Quest {quest}: {var} = {value} set on {name}."),
    );
}

/// Java's `AdminShowQuests.setQuestVar` closes every branch with `QuestList` +
/// `ExShowQuestMark` on the *edited* player, so the journal reflects the edit
/// immediately. The port set the vars in memory and sent nothing, which left
/// the client showing the step it had before — a `//setcharquest … cond 28`
/// looked like it had done nothing until the next relog rebuilt the journal.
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
    let list = crate::network::enter_world::quest_list(quests, &world.quests);
    // Java passes `qs.getCond()`; ExShowQuestMark is skipped for a custom quest
    // (id 0) and while the cond is still 0, as in `QuestState.setCond`.
    let cond = quests.0.get(quest).map(|qs| qs.cond()).unwrap_or(0);
    let mark = world
        .quests
        .quest_id(quest)
        .filter(|&id| id > 0 && cond > 0)
        .map(|id| crate::network::server_packets::ex_show_quest_mark(id, cond));
    helpers::send_to_client(world, target_cid, list);
    if let Some(mark) = mark {
        helpers::send_to_client(world, target_cid, mark);
    }
}
