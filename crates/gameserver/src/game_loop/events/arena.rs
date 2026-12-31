use crate::game_loop::helpers;
use crate::game_loop::npc;
use crate::game_loop::servitor;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::arena_events::ArenaReward;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids};

pub(super) fn set_team(world: &mut World, player: i32, team: u8) {
    crate::game_loop::character::player_info::edit_shown(world, player, |p| p.team = team);
    servitor::broadcast_team_to_summons(world, player);
}

pub(super) fn set_registered(world: &mut World, player: i32, value: bool) {
    world.comp_edit(player, |p: &mut Player| p.registered_on_event = value);
}

pub(crate) fn is_engaged(world: &World, player: i32) -> bool {
    is_engaged_elsewhere(world, player)
        || super::underground_coliseum::is_registered(world, player)
        || super::underground_coliseum::is_fighting(world, player)
}

pub(super) fn is_engaged_elsewhere(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(data::model::Player::is_registered_on_event)
        || crate::game_loop::olympiad::registration::is_registered_in_comp(world, player)
        || super::block_checker::arena_of(world, player).is_some()
}

pub(super) fn strip(world: &mut World, player: i32) {
    crate::game_loop::skills::effects::expire_active_buffs(world, player);
    for summon in servitor::summons_of(world, player) {
        crate::game_loop::skills::effects::expire_active_buffs(world, summon);
    }
}

pub(super) fn cast_on_self(world: &mut World, target: i32, (id, level): (i32, i32)) {
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level) {
        crate::game_loop::skills::effects::apply_skill_effects(world, target, target, &skill);
    }
}

pub(super) fn raise(world: &mut World, player: i32) {
    if helpers::is_dead(world, player) {
        crate::game_loop::combat::death::do_revive_with(world, player, 100, 100, 100, 100.0);
    }
    crate::game_loop::admin::vitals::heal_creature(world, player);
}

pub(super) fn send_page(
    world: &World,
    client_id: u32,
    npc_oid: i32,
    path: &str,
    values: &[(&str, &str)],
) {
    let mut html = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/{path}", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string());
    for (key, value) in values {
        html = html.replace(key, value);
    }
    let html = html
        .replace("%objectId%", &npc_oid.to_string())
        .replace("%npcname%", &npc::npc_name_or_empty(world, npc_oid));
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, &html),
    );
}

pub(super) fn pay(world: &mut World, player: i32, reward: ArenaReward, amount: i64) {
    let points = amount.to_i32();
    match reward.item_id {
        -200 => {
            let clan = crate::game_loop::clans::clan_of_or_zero(world, player);
            if clan != 0 {
                crate::game_loop::clans::add_clan_reputation(world, clan, points);
            }
        }
        -300 => {
            crate::game_loop::siege::set_fame_clamped(world, player, |fame| {
                fame.saturating_add(points)
            });
            helpers::send_sm_to_player(
                world,
                player,
                sm_ids::YOU_HAVE_ACQUIRED_S1_FAME,
                &[SmParam::Int(points)],
            );
            crate::game_loop::character::player_info::send_user_info(world, player);
        }
        item if item > 0 => give(world, player, item, amount),
        _ => {}
    }
}

pub(super) fn give(world: &mut World, player: i32, item: i32, count: i64) {
    if let Some(client_id) = helpers::client_for_player(world, player) {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            world, client_id, player, item, count,
        );
    }
}
