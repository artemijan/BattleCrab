use crate::game_loop::character::good_evil;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::audit;
use data::enums::ChatType;
use data::model::Player;
use data::model::components::player::AdminFlags;
use data::model::components::social::{PartyRef, Whisperers};
use data::model::components::space::{Position, RegionCell};
use data::model::region::regions_adjacent;
use data::model::skill::effect_flag;
use network::client_packets as cp;
use network::server_packets::{self, sm_ids};
use serde_json::json;
use tracing::warn;

pub mod block_list;
pub(crate) mod channels;
pub(crate) mod item_link;
pub(crate) mod snoop;
pub(crate) mod voiced;

use channels::{
    TRADE_CHAT_MIN_LEVEL, faction_split, hero_voice, whisper_relation_mask, world_chat,
};
use item_link::parse_and_publish_item;
use snoop::ChatLine;
use voiced::voiced_command;

const MAX_CHAT_LENGTH: usize = 105;

/// Item link markup alone runs far past the normal cap.
const MAX_CHAT_LENGTH_WITH_ITEM_LINK: usize = 500;

/// The client wraps a shift-clicked item link in ASCII backspaces.
const ITEM_LINK_MARKER: char = '\u{8}';

const GENERAL_CHAT_RANGE: f64 = 1250.0;

pub(crate) fn handle_say2(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(sender_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(mut pkt) = cp::social::Say2::read(body) else {
        return;
    };

    let Some(chat_type) = ChatType::from_client_id(pkt.chat_type) else {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "say2",
            &format!(
                "Say2: invalid chat type {} from object {sender_oid}.",
                pkt.chat_type
            ),
        );
        return;
    };
    if pkt.text.is_empty() {
        warn!("Say2: empty text from object {sender_oid}.");
        return;
    }
    let has_item_link = pkt.text.contains(ITEM_LINK_MARKER);
    let limit = if has_item_link {
        MAX_CHAT_LENGTH_WITH_ITEM_LINK
    } else {
        MAX_CHAT_LENGTH
    };
    let is_gm = world
        .objects
        .get_component::<Player>(&sender_oid)
        .is_some_and(|p| p.is_gm(&world.data));
    if !is_gm && pkt.text.chars().count() > limit {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::WHEN_A_USER_S_KEYBOARD_INPUT_EXCEEDS_A_CERTAIN_CUMULATIVE_SCORE_A_CHAT_BAN_WILL_BE_APPLIED_THIS_IS_DONE_TO_DISCOURAGE_SPAMMING_PLEASE_AVOID_POSTING_THE_SAME_MESSAGE_MULTIPLE_TIMES_DURING_A_SHORT_PERIOD);
        return;
    }

    // The L2Walker bot drives the game by whispering its own verbs, so such a
    // whisper marks a bot.
    if world.cfg.custom_misc.walker_protection
        && chat_type == ChatType::Whisper
        && data::config::custom_misc::WALKER_COMMAND_LIST
            .iter()
            .any(|c| pkt.text.starts_with(c))
    {
        super::super::moderation::punishment::illegal_action(
            world,
            sender_oid,
            &format!("Client Emulator Detect: player {sender_oid} using L2Walker."),
        );
        return;
    }

    if matches!(chat_type, ChatType::Trade | ChatType::Shout)
        && world
            .objects
            .get_component::<Player>(&sender_oid)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::SHOUT_AND_TRADE_CHATTING_CANNOT_BE_USED_WHILE_POSSESSING_A_CURSED_WEAPON,
        );
        return;
    }

    // A `.` line passes here so that voiced commands still work; each channel
    // handler repeats the ban test.
    if !pkt.text.starts_with('.')
        && super::super::moderation::punishment::is_chat_banned(world, sender_oid)
    {
        if crate::game_loop::skills::abnormal::flags_of(world, sender_oid) & effect_flag::CHAT_BLOCK
            != 0
        {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_CHATTING_IS_NOT_ALLOWED,
            );
        } else if world.cfg.chat_filter.ban_chat_channels.contains(&chat_type) {
            helpers::send_sm_bare_to_client(world, client_id, CHAT_BAN_NOTICE);
        }
        return;
    }

    // No chat on any channel while in a bout or queued for one, GMs included.
    if super::super::olympiad::in_match(world, sender_oid)
        || world.olympiad.is_registered(sender_oid)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD,
        );
        return;
    }

    // This jail gate covers four channels only and has no GM exemption; the
    // other channels are closed by [`handler_refuses`].
    if world.cfg.general.jail_disable_chat
        && matches!(
            chat_type,
            ChatType::Whisper | ChatType::Shout | ChatType::Trade | ChatType::HeroVoice
        )
        && world
            .objects
            .get_component::<Player>(&sender_oid)
            .is_some_and(|p| p.jailed)
    {
        helpers::send_message(
            world,
            client_id,
            "You can not chat with players outside of the jail.",
        );
        return;
    }

    let chat_type = if chat_type == ChatType::PetitionPlayer && is_gm {
        ChatType::PetitionGm
    } else {
        chat_type
    };

    let Some(p) = world.objects.get_component::<Player>(&sender_oid) else {
        return;
    };
    let (sender_name, sender_level) = (p.name.clone(), p.level);

    if world.cfg.general.log_chat {
        audit::record(
            audit::Category::Chat,
            json!({
                "chat_type": format!("{chat_type:?}"),
                "char_name": sender_name,
                "oid": sender_oid,
                "target": pkt.target,
                "text": pkt.text,
            }),
        );
    }

    if has_item_link && !parse_and_publish_item(world, sender_oid, &pkt.text) {
        return;
    }

    // Must run after the item links are published, which needs the raw line.
    if let Some(filtered) = world.cfg.chat_filter.filter(&pkt.text) {
        pkt.text = filtered;
    }

    let speaker = Speaker {
        client_id,
        oid: sender_oid,
        name: &sender_name,
        level: sender_level,
        is_gm,
    };
    match chat_type {
        ChatType::General => chat_general(world, &speaker, chat_type, &pkt.text),
        ChatType::Shout | ChatType::Trade => {
            chat_shout_trade(world, &speaker, chat_type, &pkt.text);
        }
        ChatType::Whisper => {
            chat_whisper(world, &speaker, chat_type, pkt.target.as_deref(), &pkt.text);
        }
        ChatType::Party => chat_party(world, &speaker, chat_type, &pkt.text),
        ChatType::PartyroomCommander | ChatType::PartyroomAll => {
            chat_partyroom(world, &speaker, chat_type, &pkt.text);
        }
        ChatType::PartyMatchRoom => chat_party_match_room(world, &speaker, chat_type, &pkt.text),
        ChatType::Clan => chat_clan(world, &speaker, chat_type, &pkt.text),
        ChatType::Alliance => chat_alliance(world, &speaker, chat_type, &pkt.text),
        ChatType::World => world_chat(world, client_id, sender_oid, &sender_name, &pkt.text),
        ChatType::HeroVoice => hero_voice(world, client_id, sender_oid, &sender_name, &pkt.text),
        ChatType::PetitionPlayer | ChatType::PetitionGm => {
            chat_petition(world, &speaker, chat_type, &pkt.text);
        }
        ChatType::Boat
        | ChatType::Announcement
        | ChatType::CriticalAnnounce
        | ChatType::Battlefield
        | ChatType::NpcGeneral
        | ChatType::NpcShout => {}
    }
}

#[derive(Clone, Copy)]
struct Speaker<'a> {
    client_id: u32,
    oid: i32,
    name: &'a str,
    level: i32,
    is_gm: bool,
}

impl<'a> Speaker<'a> {
    fn line(&self, packet: &'a [u8], chat_type: ChatType, text: &'a str) -> ChatLine<'a> {
        ChatLine {
            packet,
            chat_type,
            name: self.name,
            text,
        }
    }
}

fn say_if_allowed(
    world: &World,
    speaker: &Speaker<'_>,
    chat_type: ChatType,
    text: &str,
) -> Option<Vec<u8>> {
    if handler_refuses(world, speaker.client_id, speaker.oid, chat_type, true) {
        return None;
    }
    let say = server_packets::creature_say(speaker.oid, chat_type, speaker.name, text, None);
    Some(say)
}

fn chat_general(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let Speaker {
        client_id,
        oid: sender_oid,
        level: sender_level,
        is_gm,
        ..
    } = *speaker;
    if voiced_command(world, client_id, sender_oid, text) {
        return;
    }
    if handler_refuses(world, client_id, sender_oid, chat_type, false) {
        return;
    }
    if sender_level < world.cfg.general.minimum_chat_level && !is_gm {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::GENERAL_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER,
            &[server_packets::SmParam::Int(
                world.cfg.general.minimum_chat_level,
            )],
        );
        return;
    }
    let shown = helpers::shown_name_or_empty(world, sender_oid);
    let say = server_packets::creature_say(sender_oid, chat_type, &shown, text, None);
    let line = ChatLine {
        packet: &say,
        chat_type,
        name: &shown,
        text,
    };
    let Some(&from_pos) = world.objects.get_component::<Position>(&sender_oid) else {
        return;
    };
    let Some(&RegionCell(from_region)) = world.objects.get_component::<RegionCell>(&sender_oid)
    else {
        return;
    };
    let split = faction_split(world);
    let scrambled_text = split.then(|| good_evil::randomize(world, text));
    let scrambled = scrambled_text
        .as_deref()
        .map(|text| server_packets::creature_say(sender_oid, chat_type, &shown, text, None));
    let scrambled_line =
        scrambled
            .as_deref()
            .zip(scrambled_text.as_deref())
            .map(|(packet, text)| ChatLine {
                packet,
                chat_type,
                name: &shown,
                text,
            });
    let from_instance = helpers::instance_of(world, sender_oid);
    for cs in world.clients.values() {
        let ClientSession::InGame(s) = cs else {
            continue;
        };
        let other_oid = s.player_object_id();
        if other_oid == sender_oid {
            cs.send(say.clone());
            line.mirror(world, other_oid);
            continue;
        }
        if helpers::instance_of(world, other_oid) != from_instance {
            continue;
        }
        if block_list::is_blocked(world, other_oid, sender_oid) {
            continue;
        }
        let Some(&RegionCell(other_region)) = world.objects.get_component::<RegionCell>(&other_oid)
        else {
            continue;
        };
        if !regions_adjacent(from_region, other_region) {
            continue;
        }
        let Some(other_pos) = world.objects.get_component::<Position>(&other_oid) else {
            continue;
        };
        let dz = f64::from(other_pos.z - from_pos.z);
        if from_pos.distance_2d(other_pos).hypot(dz) <= GENERAL_CHAT_RANGE {
            let heard = match &scrambled_line {
                Some(l) if good_evil::opposed(world, sender_oid, other_oid) => l,
                _ => &line,
            };
            cs.send(heard.packet.to_vec());
            heard.mirror(world, other_oid);
        }
    }
}

fn chat_shout_trade(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let Speaker {
        client_id,
        oid: sender_oid,
        name: sender_name,
        level: sender_level,
        is_gm,
    } = *speaker;
    if handler_refuses(world, client_id, sender_oid, chat_type, true) {
        return;
    }
    if chat_type == ChatType::Shout && sender_level < world.cfg.general.minimum_chat_level && !is_gm
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::SHOUT_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER,
            &[server_packets::SmParam::Int(
                world.cfg.general.minimum_chat_level,
            )],
        );
        return;
    }
    if chat_type == ChatType::Trade
        && world
            .objects
            .get_component::<Player>(&sender_oid)
            .is_some_and(|p| p.level < TRADE_CHAT_MIN_LEVEL)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::TRADE_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER,
            &[server_packets::SmParam::Int(TRADE_CHAT_MIN_LEVEL)],
        );
        return;
    }
    let scope = if chat_type == ChatType::Trade {
        world.cfg.general.trade_chat
    } else {
        world.cfg.general.global_chat
    };
    let region_scoped = match scope {
        data::config::general::ChatScope::Region => true,
        data::config::general::ChatScope::GmOnly => is_gm,
        _ => false,
    };
    let server_wide = !region_scoped && scope == data::config::general::ChatScope::Global;
    if !region_scoped && !server_wide {
        return;
    }
    if server_wide
        && !super::super::client::flood::gate(
            world,
            client_id,
            data::config::flood_protector::FloodAction::GlobalChat,
        )
    {
        helpers::send_message(
            world,
            client_id,
            if chat_type == ChatType::Trade {
                "Do not spam trade channel."
            } else {
                "Do not spam shout channel."
            },
        );
        return;
    }
    // Regions that share a locId are one audience; a position on no region has
    // locId 0.
    let say = server_packets::creature_say(sender_oid, chat_type, sender_name, text, None);
    let line = ChatLine {
        packet: &say,
        chat_type,
        name: sender_name,
        text,
    };
    let Some(from_pos) = world.objects.get_component::<Position>(&sender_oid) else {
        return;
    };
    let from_region = world
        .data
        .map_region
        .region_at(from_pos.x, from_pos.y)
        .map_or(0, |r| r.loc_id);
    let from_instance = helpers::instance_of(world, sender_oid);
    let split = faction_split(world);
    for cs in world.clients.values() {
        let ClientSession::InGame(s) = cs else {
            continue;
        };
        let other_oid = s.player_object_id();
        if block_list::is_blocked(world, other_oid, sender_oid) {
            continue;
        }
        if split && !good_evil::same_side(world, sender_oid, other_oid) {
            continue;
        }
        if server_wide {
            cs.send(say.clone());
            line.mirror(world, other_oid);
            continue;
        }
        // Shout tests both players' block lists, Trade only the listener's.
        // This is intended.
        if chat_type == ChatType::Shout && block_list::is_blocked(world, sender_oid, other_oid) {
            continue;
        }
        if helpers::instance_of(world, other_oid) != from_instance {
            continue;
        }
        let Some(other_pos) = world.objects.get_component::<Position>(&other_oid) else {
            continue;
        };
        let other_region = world
            .data
            .map_region
            .region_at(other_pos.x, other_pos.y)
            .map_or(0, |r| r.loc_id);
        if from_region == other_region {
            cs.send(say.clone());
            line.mirror(world, other_oid);
        }
    }
}

fn chat_whisper(
    world: &mut World,
    speaker: &Speaker<'_>,
    chat_type: ChatType,
    target: Option<&str>,
    text: &str,
) {
    let Speaker {
        client_id,
        oid: sender_oid,
        name: sender_name,
        level: sender_level,
        is_gm,
    } = *speaker;
    if handler_refuses(world, client_id, sender_oid, chat_type, true) {
        return;
    }
    let target_name = target.unwrap_or_default();
    if crate::game_loop::npc::fake_player::whisper(world, client_id, sender_oid, target_name, text)
        .is_some()
    {
        return;
    }
    // The lookup ignores case, so the reply echoes the stored name, not the
    // typed one. It also finds offline shops.
    let receiver_oid = super::super::party::find_player_by_name(world, target_name)
        .map(|(_, oid)| oid)
        .or_else(|| {
            world.offline_traders.keys().copied().find(|&oid| {
                helpers::player(world, oid)
                    .is_some_and(|p| p.name.eq_ignore_ascii_case(target_name))
            })
        });
    // A receiver in silence mode answers exactly like an absent one.
    let receiver = receiver_oid
        .filter(|oid| {
            !world
                .objects
                .get_component::<AdminFlags>(oid)
                .is_some_and(|f| f.silence)
        })
        .and_then(|oid| {
            world
                .objects
                .get_component::<Player>(&oid)
                .map(|p| (oid, p.name.clone(), p.jailed))
        });
    let Some((receiver_oid, receiver_name, receiver_jailed)) = receiver else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return;
    };
    if world.cfg.general.jail_disable_chat && receiver_jailed && !is_gm {
        helpers::send_message(world, client_id, "Player is in jail.");
        return;
    }
    if super::super::moderation::punishment::is_chat_banned(world, receiver_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return;
    }
    let Some(receiver_client) = helpers::client_for_player(world, receiver_oid) else {
        helpers::send_message(world, client_id, "Player is in offline mode.");
        return;
    };
    if faction_split(world) && good_evil::opposed(world, sender_oid, receiver_oid) {
        helpers::send_message(world, client_id, "Player belongs to the opposing faction.");
        return;
    }
    // Below the minimum level a character may answer a whisper but not start a
    // conversation.
    if sender_level < world.cfg.general.minimum_chat_level
        && !world
            .objects
            .get_component::<Whisperers>(&sender_oid)
            .is_some_and(|w| w.0.contains(&receiver_oid))
        && !is_gm
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::NON_PREMIUM_USERS_LV_S1_OR_LOWER_CAN_RESPOND_TO_A_WHISPER_BUT_CANNOT_INITIATE_IT,
            &[server_packets::SmParam::Int(
                world.cfg.general.minimum_chat_level,
            )],
        );
        return;
    }
    // Both refusals get the same message, so a blocked sender cannot tell which
    // it was.
    if block_list::is_blocked(world, receiver_oid, sender_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return;
    }
    match world.objects.get_component_mut::<Whisperers>(&receiver_oid) {
        Some(w) => {
            w.0.insert(sender_oid);
        }
        None => world.objects.add_components(
            &receiver_oid,
            Whisperers(rustc_hash::FxHashSet::from_iter([sender_oid])),
        ),
    }
    let mask = whisper_relation_mask(world, sender_oid, receiver_oid);
    let said = server_packets::creature_say(
        sender_oid,
        chat_type,
        sender_name,
        text,
        Some((mask, sender_level)),
    );
    helpers::send_to_client(world, receiver_client, said.clone());
    ChatLine {
        packet: &said,
        chat_type,
        name: sender_name,
        text,
    }
    .mirror(world, receiver_oid);
    let echo_name = format!("->{receiver_name}");
    let echo = server_packets::creature_say(
        sender_oid,
        chat_type,
        &echo_name,
        text,
        Some((mask, sender_level)),
    );
    helpers::send_to_client(world, client_id, echo.clone());
    ChatLine {
        packet: &echo,
        chat_type,
        name: &echo_name,
        text,
    }
    .mirror(world, sender_oid);
}

fn chat_party(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let Speaker {
        client_id,
        oid: sender_oid,
        ..
    } = *speaker;
    if !world.objects.has_component::<PartyRef>(&sender_oid) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_PARTY);
        return;
    }
    let Some(say) = say_if_allowed(world, speaker, chat_type, text) else {
        return;
    };
    let line = speaker.line(&say, chat_type, text);
    super::super::party::party_say(world, sender_oid, &line);
}

fn chat_partyroom(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let sender_oid = speaker.oid;
    let Some(party_id) = super::super::party::command_channel::party_id_of(world, sender_oid)
    else {
        return;
    };
    let Some(cc_id) = super::super::party::command_channel::cc_id_of_party(world, party_id) else {
        return;
    };
    let may_speak = if chat_type == ChatType::PartyroomCommander {
        world
            .command_channels
            .get(&cc_id)
            .is_some_and(|cc| cc.is_leader(sender_oid))
    } else {
        world
            .parties
            .get(&party_id)
            .is_some_and(|p| p.is_leader(sender_oid))
    };
    if !may_speak {
        return;
    }
    let Some(say) = say_if_allowed(world, speaker, chat_type, text) else {
        return;
    };
    let line = speaker.line(&say, chat_type, text);
    super::super::party::command_channel::broadcast_creature_say_to_cc(
        world, cc_id, &line, sender_oid,
    );
}

fn chat_party_match_room(
    world: &mut World,
    speaker: &Speaker<'_>,
    chat_type: ChatType,
    text: &str,
) {
    let Speaker {
        client_id,
        oid: sender_oid,
        name: sender_name,
        ..
    } = *speaker;
    let say = server_packets::creature_say(sender_oid, chat_type, sender_name, text, None);
    if let Some(room_id) = world.matching_rooms.room_id_of(sender_oid) {
        if handler_refuses(world, client_id, sender_oid, chat_type, true) {
            return;
        }
        let members = world
            .matching_rooms
            .get(room_id)
            .map_or_default(data::model::matching_room::MatchingRoom::all_members);
        let line = ChatLine {
            packet: &say,
            chat_type,
            name: sender_name,
            text,
        };
        let split = faction_split(world);
        for oid in members {
            if split && !good_evil::same_side(world, sender_oid, oid) {
                continue;
            }
            line.send_to(world, oid);
        }
    }
}

fn chat_clan(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let Speaker {
        client_id,
        oid: sender_oid,
        ..
    } = *speaker;
    let clan_id = clan_of_or_zero(world, sender_oid);
    let Some(clan) = world.clans.get(&clan_id).filter(|_| clan_id != 0) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_CLAN);
        return;
    };
    let Some(say) = say_if_allowed(world, speaker, chat_type, text) else {
        return;
    };
    let line = speaker.line(&say, chat_type, text);
    for m in &clan.members {
        if block_list::is_blocked(world, m.char_id, sender_oid) {
            continue;
        }
        line.send_to(world, m.char_id);
    }
}

/// Unlike clan chat, no block-list filter here.
fn chat_alliance(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let clan_id = clan_of_or_zero(world, speaker.oid);
    let ally_id = world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
    if clan_id == 0 || ally_id == 0 {
        let not_allied = sm_ids::YOU_ARE_NOT_IN_AN_ALLIANCE;
        helpers::send_sm_bare_to_client(world, speaker.client_id, not_allied);
        return;
    }
    let Some(say) = say_if_allowed(world, speaker, chat_type, text) else {
        return;
    };
    let line = speaker.line(&say, chat_type, text);
    for ally_clan in super::super::clans::ally_clan_ids(world, ally_id) {
        let Some(clan) = world.clans.get(&ally_clan) else {
            continue;
        };
        for m in &clan.members {
            line.send_to(world, m.char_id);
        }
    }
}

fn chat_petition(world: &mut World, speaker: &Speaker<'_>, chat_type: ChatType, text: &str) {
    let Speaker {
        client_id,
        oid: sender_oid,
        ..
    } = *speaker;
    if handler_refuses(world, client_id, sender_oid, chat_type, true) {
        return;
    }
    if !world.petitions.is_player_in_consultation(sender_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_CURRENTLY_NOT_IN_A_PETITION_CHAT,
        );
        return;
    }
    super::super::moderation::petition::send_active_petition_message(world, sender_oid, text);
}

/// Sent without filling its `$s1`.
const CHAT_BAN_NOTICE: i16 = sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED_IF_YOU_TRY_TO_CHAT_BEFORE_THE_PROHIBITION_IS_REMOVED_THE_PROHIBITION_TIME_WILL_INCREASE_EVEN_FURTHER_CHATTING_BAN_TIME_REMAINING_S1_SEC;

/// Returns true when the line was refused. The ban test stops a `.` line that
/// is not a voiced command.
fn handler_refuses(
    world: &World,
    client_id: u32,
    sender_oid: i32,
    chat_type: ChatType,
    check_jail: bool,
) -> bool {
    if world.cfg.chat_filter.ban_chat_channels.contains(&chat_type)
        && super::super::moderation::punishment::is_chat_banned(world, sender_oid)
    {
        helpers::send_sm_bare_to_client(world, client_id, CHAT_BAN_NOTICE);
        return true;
    }
    if check_jail
        && world.cfg.general.jail_disable_chat
        && world
            .objects
            .get_component::<Player>(&sender_oid)
            .is_some_and(|p| p.jailed && !p.is_gm(&world.data))
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED);
        return true;
    }
    false
}
