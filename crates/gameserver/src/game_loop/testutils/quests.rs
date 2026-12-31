//! Quest state, and talking to NPCs.

use super::*;

/// `player`'s entry for `quest`, if they have one — the lookup the questions
/// below all start from. `None` when they never started it: no `Quests`
/// component, or no entry for the id.
pub(crate) fn quest_of<'a>(
    world: &'a World,
    player: i32,
    quest: &str,
) -> Option<&'a model::quest::QuestState> {
    world
        .objects
        .get_component::<model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(quest))
}

/// Whether `player` has `quest` marked completed.
pub(crate) fn quest_completed(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(data::model::quest::QuestState::is_completed)
}

/// Whether `player` has `quest` STARTED — Java `QuestState.isStarted`.
pub(crate) fn quest_started(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(data::model::quest::QuestState::is_started)
}

/// A quest variable read as an int — `QuestState::get_int`, so a missing quest,
/// a missing var and an unparseable one all read 0.
pub(crate) fn quest_var_int(world: &World, player: i32, quest: &str, var: &str) -> i32 {
    quest_of(world, player, quest).map_or(0, |qs| qs.get_int(var))
}

/// The stored `state` byte of `player`'s `quest` (`model::quest::state::*`).
pub(crate) fn quest_state(world: &World, player: i32, quest: &str) -> Option<u8> {
    quest_of(world, player, quest).map(|qs| qs.state)
}

pub(crate) fn quest_cond(world: &World, player: i32, quest: &str) -> Option<i32> {
    quest_of(world, player, quest).map(data::model::quest::QuestState::cond)
}

/// Sets `var` of a `quest` the player has.
pub(crate) fn set_quest_var(world: &mut World, player: i32, quest: &str, var: &str, value: &str) {
    let quests = world.comp_mut::<model::components::social::Quests>(player);
    let qs = quests.0.get_mut(quest).unwrap();
    qs.vars.insert(var.into(), value.into());
}

/// What the quest window of client 1's `player` counts.
pub(crate) fn quest_log(world: &mut World, player: i32, quest: &str) -> Vec<(i32, bool, i32)> {
    let script = world.quests.by_name(quest).expect("registered").clone();
    let mut ctx = game_loop::quests::QuestCtx::outside_event(world, 1, player, script.clone());
    script.npc_log_list(&mut ctx)
}

pub(crate) fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

pub(crate) fn talk(world: &mut World, npc: i32, quest: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Script {quest}")));
}

pub(crate) fn stand_by(world: &mut World, player: i32, npc: i32) {
    let p = *world.position(npc);
    if let Some(me) = world.objects.get_component_mut::<Position>(&player) {
        (me.x, me.y, me.z) = (p.x + 50, p.y, p.z);
    }
}

pub(crate) fn menu(world: &mut World, player: i32, npc: i32, ask: i32, reply: i32) {
    let row = format!("menu_select?ask={ask}&reply={reply}");
    crate::game_loop::quests::dispatch::notify_menu_select(world, 1, player, npc, &row);
}

pub(crate) fn first_talk(world: &mut World, player: i32, npc: i32) {
    let npc_id = game_loop::npc::npc_id_of(world, npc).unwrap();
    world
        .objects
        .add_components(&player, data::model::components::player::LastFolkNpc(npc));
    crate::game_loop::quests::notify_first_talk(world, 1, player, npc, npc_id);
}

/// The player steps to `spot`, as a walk would end.
pub(crate) fn step(world: &mut World, player: i32, spot: (i32, i32, i32)) {
    set_position(world, player, spot);
    world.set_player_region(
        player,
        data::model::region::region_of(spot.0, spot.1, spot.2),
    );
    game_loop::space::zones::revalidate_zone(world, player, true);
}
