use super::*;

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

pub(crate) fn quest_completed(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(data::model::quest::QuestState::is_completed)
}

pub(crate) fn quest_started(world: &World, player: i32, quest: &str) -> bool {
    quest_of(world, player, quest).is_some_and(data::model::quest::QuestState::is_started)
}

/// A missing quest, a missing var and an unparseable one all read 0.
pub(crate) fn quest_var_int(world: &World, player: i32, quest: &str, var: &str) -> i32 {
    quest_of(world, player, quest).map_or(0, |qs| qs.get_int(var))
}

pub(crate) fn quest_state(world: &World, player: i32, quest: &str) -> Option<u8> {
    quest_of(world, player, quest).map(|qs| qs.state)
}

pub(crate) fn quest_cond(world: &World, player: i32, quest: &str) -> Option<i32> {
    quest_of(world, player, quest).map(data::model::quest::QuestState::cond)
}

pub(crate) fn set_quest_var(world: &mut World, player: i32, quest: &str, var: &str, value: &str) {
    let quests = world.comp_mut::<model::components::social::Quests>(player);
    let qs = quests.0.get_mut(quest).unwrap();
    qs.vars.insert(var.into(), value.into());
}

pub(crate) fn put_quest_in_state(world: &mut World, player: i32, quest: &str, state: u8) {
    let quests = world.comp_mut::<model::components::social::Quests>(player);
    quests.0.entry(quest.to_string()).or_default().state = state;
}

pub(crate) fn complete_quest(world: &mut World, player: i32, quest: &str) {
    put_quest_in_state(world, player, quest, model::quest::state::COMPLETED);
}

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

pub(crate) fn press_beside(world: &mut World, player: i32, npc: i32, script: &str, button: &str) {
    stand_by(world, player, npc);
    event(world, npc, script, button);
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

pub(crate) fn step(world: &mut World, player: i32, spot: (i32, i32, i32)) {
    set_position(world, player, spot);
    world.set_player_region(
        player,
        data::model::region::region_of(spot.0, spot.1, spot.2),
    );
    game_loop::space::zones::revalidate_zone(world, player, true);
}
