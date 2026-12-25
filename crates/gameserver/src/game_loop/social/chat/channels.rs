//! World chat, hero voice, and the faction and whisper-relation tests the
//! channel handlers share.

use super::snoop::ChatLine;
use super::{block_list, handler_refuses};
use crate::game_loop::character::good_evil;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::enums::ChatType;
use data::model::Player;
use network::server_packets::{self, sm_ids};

/// `ChatTrade`'s own level gate — a literal 20 in Java, unrelated to
/// `MinimumChatLevel`, and with no counterpart on Shout.
pub(super) const TRADE_CHAT_MIN_LEVEL: i32 = 20;

/// The speaker's remaining world-chat allowance, i.e. what `ExWorldChatCnt`
/// reports: Java's constructor arithmetic
/// `level < WORLD_CHAT_MIN_LEVEL ? 0 : max(points - used, 0)`.
///
/// `points` is Java's `getWorldChatPoints()` — `WorldChatPointsPerDay` scaled
/// by the `Stat.WORLD_CHAT_POINTS` add/mul. **No skill, item or effect on this
/// dist grants that stat**, so the config value *is* the quota here and the
/// stat is not modelled; grep the datapack before assuming that still holds if
/// a later chronicle's data lands.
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

/// Java `Player.getWorldChatPoints()`: `(int) ((WorldChatPointsPerDay +
/// getAdd(WORLD_CHAT_POINTS, 0)) * getMul(WORLD_CHAT_POINTS, 1))`.
pub(crate) fn world_chat_points(world: &World, player_oid: i32) -> i32 {
    use crate::game_loop::helpers::{stat_add, stat_mul};
    use data::model::stats::Stat;
    ((f64::from(world.cfg.general.world_chat_points_per_day)
        + stat_add(world, player_oid, Stat::WorldChatPoints))
        * stat_mul(world, player_oid, Stat::WorldChatPoints)) as i32
}

/// Port of `handlers/chathandlers/ChatWorld` — the server-wide channel, gated
/// by a minimum level, a daily point quota and a per-speaker reuse window.
///
/// The gate order is Java's, and it matters: the **level** check runs before
/// the jail and quota checks, so an under-levelled character is told to level
/// up rather than told their quota is spent.
///
/// Its `isChatBanned() && BAN_CHAT_CHANNELS.contains(type)` branch sits between
/// the level and jail tests. `Say2` stops a banned speaker's ordinary line
/// first, so the branch is reached only by a line that starts with ".".
///
/// The `FACTION_SYSTEM_ENABLED && FACTION_SPECIFIC_CHAT` split (the speaker's
/// side only) is off on this dist (`EnableFactionSystem = False`), so every
/// online player hears the line.
pub(super) fn world_chat(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    sender_name: &str,
    text: &str,
) {
    // Java returns *silently* when the system is off — no notice to the
    // speaker, so the line simply vanishes.
    if !world.cfg.general.world_chat_enabled {
        return;
    }

    let now = commons::util::now_millis();
    // Java `REUSE.values().removeIf(now::isAfter)`: drop entries whose instant
    // is already in the past. Runs before the gates, as upstream, so a lapsed
    // window is gone even when this call goes on to be refused for some other
    // reason.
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

    // The ban test, then the handler's own `JailDisableChat` test — `Say2`'s
    // jail gate does not cover this channel. Both are `handler_refuses`.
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

    // The reuse window. Java guards *both* the check and the later stamp with
    // `getSeconds() > 0`, so an interval of 0 disables the window rather than
    // making it instantaneous.
    let interval_secs = world.cfg.general.world_chat_interval_secs;
    if interval_secs > 0
        && let Some(&until) = world.world_chat_reuse.get(&sender_oid)
        && until > now
    {
        // Java `Duration.between(now, instant).getSeconds()` truncates, so a
        // 19.4 s wait reports 19 — matched by the integer division here.
        let remaining = ((until - now) / 1000) as i32;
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

    // Java `activeChar.isNotBlocked(player)` — despite reading as "the speaker
    // is not blocked", `isNotBlocked` resolves against **`player`'s** list
    // (`!player.getBlockList().isBlockAll() &&
    // !player.getBlockList().isInBlockList(this)`), so it is the listener's
    // list here exactly as on every other channel. The method name is the trap.
    let say = server_packets::creature_say(sender_oid, ChatType::World, sender_name, text, None);
    let line = ChatLine {
        packet: &say,
        chat_type: ChatType::World,
        name: sender_name,
        text,
    };
    // The faction split (off on the dist): Java walks the speaker's side's
    // map instead of every player, so a speaker on no side reaches no one.
    let split = faction_split(world);
    for listener in world.in_game_player_oids() {
        if split && !good_evil::same_side(world, sender_oid, listener) {
            continue;
        }
        if block_list::is_not_blocked(world, listener, sender_oid) {
            line.send_to(world, listener);
        }
    }

    // Spend the point, then tell the speaker what is left. Java writes the
    // variable through `setWorldChatUsed`, which the memory-first autosave
    // flushes with the rest of the character.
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

/// Port of `handlers/chathandlers/ChatHeroVoice` — the hero channel (`%`):
/// server-wide, heroes only, one line per ten seconds.
///
/// The ban and jail tests follow the hero test. `Say2` has already stopped a
/// banned speaker's ordinary line and every jailed speaker on this channel,
/// so only the ban test can still fire, for a line that starts with ".". With
/// the faction split on (off on this dist) only the speaker's side hears it.
pub(super) fn hero_voice(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    sender_name: &str,
    text: &str,
) {
    // `!activeChar.isHero() && !activeChar.isGM()`.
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
    // `canUseHeroVoice()` — the one chat channel this dist rate-limits
    // (`FloodProtectorHeroVoiceInterval = 100` ticks, the ten seconds the
    // refusal line names). Java answers with `sendMessage(String)`, a literal
    // line, reproduced verbatim. `flood::gate` carries Java's GM exemption.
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
    // `!BlockList.isBlocked(player, activeChar)` — the *listener's* list, one
    // way only, speaker included (`World.getPlayers` is everyone).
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

/// `FACTION_SYSTEM_ENABLED && FACTION_SPECIFIC_CHAT` (`EnableFactionChat`):
/// the chat channels keep the Good-vs-Evil sides apart. Off on this dist.
pub(super) fn faction_split(world: &World) -> bool {
    good_evil::enabled(world) && world.cfg.custom_misc.faction_specific_chat
}

/// The `CreatureSay` whisper-tail relation mask (receiver's view of the
/// sender), as Java's player constructor builds it: 0x01 friend, 0x02 same
/// clan, 0x04 mentor or mentee of each other, 0x08 same alliance, and 0x10
/// for a GM sender, whose level is then left out.
pub(super) fn whisper_relation_mask(world: &World, sender_oid: i32, receiver_oid: i32) -> u8 {
    let player = |oid| world.objects.get_component::<data::model::Player>(&oid);
    let mut mask = 0;
    if let (Some(receiver), Some(sender)) = (player(receiver_oid), player(sender_oid)) {
        if helpers::is_friend(world, receiver_oid, sender_oid) {
            mask |= 0x01;
        }
        if receiver.clan_id > 0 && receiver.clan_id == sender.clan_id {
            mask |= 0x02;
        }
        if world.mentoring.is_pair(receiver_oid, sender_oid)
            || world.mentoring.is_pair(sender_oid, receiver_oid)
        {
            mask |= 0x04;
        }
        if receiver.ally_id > 0 && receiver.ally_id == sender.ally_id {
            mask |= 0x08;
        }
    }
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
