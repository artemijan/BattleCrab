use super::snoop::ChatLine;
use super::{block_list, handler_refuses};
use crate::game_loop::character::good_evil;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::ChatType;
use data::model::Player;
use network::server_packets::{self, sm_ids};

pub(super) const TRADE_CHAT_MIN_LEVEL: i32 = 20;

pub(crate) fn world_chat_points_left(world: &World, player_oid: i32) -> i32 {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return 0;
    };
    if p.level < world.cfg.general.world_chat_min_level {
        return 0;
    }
    let used = get_used_world_chat(world, player_oid);
    (world_chat_points(world, player_oid) - used).max(0)
}

pub(crate) fn world_chat_points(world: &World, player_oid: i32) -> i32 {
    use crate::game_loop::helpers::{stat_add, stat_mul};
    use data::model::stats::Stat;
    ((f64::from(world.cfg.general.world_chat_points_per_day)
        + stat_add(world, player_oid, Stat::WorldChatPoints))
        * stat_mul(world, player_oid, Stat::WorldChatPoints))
    .to_i32()
}

/// The level check runs first, so an under-levelled character is told to level
/// up rather than that the quota is spent.
pub(super) fn world_chat(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    sender_name: &str,
    text: &str,
) {
    if !world.cfg.general.world_chat_enabled {
        return;
    }

    let now = commons::util::now_millis();
    world.world_chat_reuse.retain(|_, until| *until >= now);

    let Some(p) = world.objects.get_component::<Player>(&sender_oid) else {
        return;
    };
    let level = p.level;

    let min_level = world.cfg.general.world_chat_min_level;
    if level < min_level {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::YOU_CAN_USE_WORLD_CHAT_FROM_LV_S1,
                &[commons::system_messages::SmParam::Int(min_level)],
            ),
        );
        return;
    }

    if handler_refuses(world, client_id, sender_oid, ChatType::World, true) {
        return;
    }

    let used = get_used_world_chat(world, sender_oid);
    if used >= world_chat_points(world, sender_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_SPENT_YOUR_WORLD_CHAT_QUOTA_FOR_THE_DAY_THE_WORLD_CHAT_QUOTA_RESETS_AT_7AM_EVERYDAY,
        );
        return;
    }

    // An interval of 0 disables the reuse window.
    let interval_secs = world.cfg.general.world_chat_interval_secs;
    if interval_secs > 0
        && let Some(&until) = world.world_chat_reuse.get(&sender_oid)
        && until > now
    {
        let remaining = ((until - now) / 1000).to_i32();
        helpers::send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_S1_SEC_UNTIL_YOU_ARE_ABLE_TO_USE_WORLD_CHAT,
                &[commons::system_messages::SmParam::Int(remaining)],
            ),
        );
        return;
    }

    let say = server_packets::creature_say(sender_oid, ChatType::World, sender_name, text, None);
    let line = ChatLine {
        packet: &say,
        chat_type: ChatType::World,
        name: sender_name,
        text,
    };
    let split = faction_split(world);
    for listener in world.in_game_player_oids() {
        if split && !good_evil::same_side(world, sender_oid, listener) {
            continue;
        }
        if block_list::is_not_blocked(world, listener, sender_oid) {
            line.send_to(world, listener);
        }
    }

    helpers::set_player_var_int(
        world,
        sender_oid,
        data::model::components::player::WORLD_CHAT_USED,
        used + 1,
    );
    let left = world_chat_points_left(world, sender_oid);
    helpers::send_to_client(world, client_id, server_packets::ex_world_chat_cnt(left));
    if interval_secs > 0 {
        world
            .world_chat_reuse
            .insert(sender_oid, now + interval_secs * 1000);
    }
    crate::game_loop::quests::notify_world_chat(world, sender_oid);
}

pub(super) fn hero_voice(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    sender_name: &str,
    text: &str,
) {
    let may_speak = world
        .objects
        .get_component::<Player>(&sender_oid)
        .is_some_and(|p| p.is_hero || p.is_gm(&world.data));
    if !may_speak {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ONLY_HEROES_CAN_ENTER_THE_HERO_CHANNEL,
        );
        return;
    }
    if handler_refuses(world, client_id, sender_oid, ChatType::HeroVoice, true) {
        return;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::HeroVoice,
    ) {
        helpers::send_message(
            world,
            client_id,
            "Action failed. Heroes are only able to speak in the global channel once every 10 seconds.",
        );
        return;
    }
    let say =
        server_packets::creature_say(sender_oid, ChatType::HeroVoice, sender_name, text, None);
    let line = ChatLine {
        packet: &say,
        chat_type: ChatType::HeroVoice,
        name: sender_name,
        text,
    };
    let split = faction_split(world);
    for listener in world.in_game_player_oids() {
        if split && !good_evil::same_side(world, sender_oid, listener) {
            continue;
        }
        if !block_list::is_blocked(world, listener, sender_oid) {
            line.send_to(world, listener);
        }
    }
}

pub(super) fn faction_split(world: &World) -> bool {
    good_evil::enabled(world) && world.cfg.custom_misc.faction_specific_chat
}

/// Whisper relation mask, from the receiver's view: 0x01 friend, 0x02 same
/// clan, 0x04 mentor and mentee, 0x08 same alliance, 0x10 GM sender (whose
/// level is then left out).
pub(super) fn whisper_relation_mask(world: &World, sender_oid: i32, receiver_oid: i32) -> u8 {
    let mut mask = helpers::relation_mask(world, receiver_oid, sender_oid).unwrap_or(0);
    if helpers::is_gm(world, sender_oid) {
        mask |= 0x10;
    }
    mask
}

fn get_used_world_chat(world: &World, player_oid: i32) -> i32 {
    helpers::player_var_int(
        world,
        player_oid,
        data::model::components::player::WORLD_CHAT_USED,
        0,
    )
}
