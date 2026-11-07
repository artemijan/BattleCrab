//! Port of `clientpackets/Say2` and the `handlers/chat/channels/*` handlers
//! (General, Shout, Trade, Whisper, Party, Clan, Alliance, PartyMatchRoom,
//! PartyRoomAll, PartyRoomCommander, HeroVoice, World, Universal, Petition),
//! the GM snoop, and the shift-click item link pair
//! `RequestExRqItemLink`/`ExRpItemLink`.
//!
//! The handlers live in the datapack (`dist/game/data/scripts/handlers/chat/`),
//! reached through `ChatHandler`, so a `java/`-only grep finds none of them.
//!
//! `Say2`'s order: the `UI_EVENT=` requests on `MSNCHAT`, an unknown channel or
//! empty text (both disconnect), the length cap, L2Walker, the cursed weapon,
//! the chat ban (every line but a `.` one), the Olympiad, the four-channel jail
//! gate, a GM's petition line swapped to the GM side, `LogChat`, the item
//! links, the say filter, then the handler. A channel with no handler is
//! dropped.
//!
//! Quirks kept from Java:
//! - Each handler repeats the chat-ban check, which only a `.` line reaches,
//!   and only on a `BanChatChannels` channel; a banned player's `.` party line
//!   is said.
//! - Each handler also has a jail check with a GM escape and sm 147. On
//!   Whisper, Shout, Trade and Hero voice it never fires, since `Say2`'s own
//!   gate (no GM escape, a literal line) took every jailed speaker first.
//! - Trade's region branch reads `GlobalChat`; only its server-wide branch
//!   reads `TradeChat`. Its level gate is a literal 20 with no GM escape.
//! - The share-location fee is paid before the `GlobalChat` flood protector
//!   can refuse the line.
//! - Universal refuses a speaker without premium with the L-Coin message.
//! - A whisper to a player in silence mode reads as "not online"; a whisper to
//!   an offline shop as "Player is in offline mode.".
//! - The snoop follows what the snooped player receives, not what they say
//!   (`CreatureSay.runImpl`). A cycle of GMs snooping each other recurses
//!   forever in Java; the port stops at a GM already in the chain.
//!
//! Not ported yet: the castle-war mercenary
//! silence (batch 7), the Olympiad hidden names and transformation names that
//! `getVisibleName` returns, and mentoring's whisper bit (batch 6).

use crate::enums::ChatType;
use crate::game_loop::character::faction;
use crate::game_loop::character::inventory;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::space::Position;
use crate::model::inventory::{Inventory, ItemInstance};
use crate::model::skill::effect_flag;
use crate::network::client_packets as cp;
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;
use commons::audit;
use serde_json::json;
use tracing::warn;

pub mod block_list;

/// Java `Say2`'s no-item-link cap (105 chars, "verified on official").
const MAX_CHAT_LENGTH: usize = 105;

/// Java `Say2`'s cap for a line that carries at least one shift-clicked item
/// link: the link markup alone runs well past 105 chars, so the limit is
/// raised to 500 whenever the text contains [`ITEM_LINK_MARKER`].
const MAX_CHAT_LENGTH_WITH_ITEM_LINK: usize = 500;

/// The delimiter the client wraps a shift-clicked item link in — an ASCII
/// backspace (Java's bare `8` in `_text.indexOf(8)`). The markup between a
/// pair of them looks like
/// `\x08\tType=1\tID=268501230\tColor=0\tUnderline=0\tTitle=Squire's Sword\x08`.
const ITEM_LINK_MARKER: char = '\u{8}';

/// `ChatGeneral`'s `forEachVisibleObjectInRange` radius (3D).
const GENERAL_CHAT_RANGE: i32 = 1250;

/// `Say2.UI_EVENT_PREFIX`: a client UI request riding on `MSNCHAT`.
const UI_EVENT_PREFIX: &str = "UI_EVENT=";
const UI_EVENT_SHOW_DROP_LIST: &str = "SHOWDROPLIST";

/// `Say2.onUiEvent`: `SHOWDROPLIST;<npcId>` — for a GM, or anyone with
/// `AltGameViewNpc` — opens the drop window of the targeted NPC when its id
/// matches (a fake player excluded). Every other event is ignored.
fn on_ui_event(world: &World, client_id: u32, oid: i32, event: &str) {
    let mut args = event.split(';');
    if args.next() != Some(UI_EVENT_SHOW_DROP_LIST)
        || !(helpers::is_gm(world, oid) || world.cfg.npc.alt_game_view_npc)
    {
        return;
    }
    let Some(npc_id) = args.next().and_then(|a| a.trim().parse::<i32>().ok()) else {
        return;
    };
    // "Only the drops of the targeted NPC can be requested."
    let Some(target) = crate::game_loop::combat::target::current(world, oid) else {
        return;
    };
    if crate::game_loop::npc::npc_id_of(world, target) == Some(npc_id)
        && !crate::game_loop::npc::fake_player::is_fake_player(world, target)
    {
        crate::game_loop::npc::view::send_monster_drop_list(world, client_id, oid, target);
    }
}

pub(crate) fn handle_say2(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(sender_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(mut pkt) = cp::social::Say2::read(body) else {
        return;
    };

    // "Client UI events are sent as chat messages and are never shown as
    // chat."
    if pkt.chat_type == ChatType::MsnChat.client_id() && pkt.text.starts_with(UI_EVENT_PREFIX) {
        on_ui_event(
            world,
            client_id,
            sender_oid,
            &pkt.text[UI_EVENT_PREFIX.len()..],
        );
        return;
    }

    // Java `ChatType.findByClientId` → null: "Invalid type", ActionFailed and
    // a disconnect.
    let Some(mut chat_type) = ChatType::from_client_id(pkt.chat_type) else {
        warn!(
            "Say2: Invalid type: {} from object {sender_oid} text: {}",
            pkt.chat_type, pkt.text
        );
        helpers::send_action_failed(world, client_id);
        helpers::kick_client(world, client_id);
        return;
    };

    // `player.isMercenary()` returns here; the castle-war mercenaries are
    // PLAN E13 batch 7, and nobody is one until then.

    // "sending empty text. Possible packet hack!": ActionFailed and a
    // disconnect.
    if pkt.text.is_empty() {
        warn!("Say2: object {sender_oid} sending empty text. Possible packet hack!");
        helpers::send_action_failed(world, client_id);
        helpers::kick_client(world, client_id);
        return;
    }

    // The length cap: 500 for a line carrying an item link, 105 otherwise, a
    // GM exempt from both. Java counts UTF-16 units.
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
    if !is_gm && pkt.text.encode_utf16().count() > limit {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::KEYBOARD_INPUT_SPAM_WARNING);
        return;
    }

    // `L2WalkerProtection`: a whisper opening with one of the L2Walker bot's
    // verbs is taken as proof of an emulator. Java punishes with
    // `DefaultPunish` and drops the line.
    if world.cfg.custom_misc.walker_protection
        && chat_type == ChatType::Whisper
        && crate::config::custom_misc::WALKER_COMMAND_LIST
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

    // A cursed weapon silences Trade and Shout.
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

    // A chat-banned player's line is dropped on every channel unless it opens
    // with `.`. Under a `BlockChat` debuff (the bot-report punishment) they are
    // told they were reported; otherwise the prohibition notice, on a
    // `BanChatChannels` channel only. A `.` line goes on to the handler, which
    // runs its own ban check (see [`refuse_chat_banned`]).
    if !pkt.text.starts_with('.')
        && super::super::moderation::punishment::is_chat_banned(world, sender_oid)
    {
        if super::super::abnormal::flags_of(world, sender_oid) & effect_flag::CHAT_BLOCK != 0 {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_CHATTING_IS_NOT_ALLOWED,
            );
        } else if world.cfg.chat_filter.ban_chat_channels.contains(&chat_type) {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::CHAT_BAN_TIME_WILL_INCREASE);
        }
        return;
    }

    // No chat at all in a bout or in the queue, GM or not.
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

    // `Say2`'s jail gate: four channels, no GM escape, a literal line. The
    // handlers carry a second jail check with a GM escape and sm 147, which
    // is the one the other channels meet (see [`refuse_jailed`]).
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

    // A GM's petition line is the GM side of the consultation.
    if chat_type == ChatType::PetitionPlayer && is_gm {
        chat_type = ChatType::PetitionGm;
    }

    // `LogChat`: after every filter and the petition swap, before the line is
    // delivered. A whisper records the addressee too.
    if world.cfg.general.log_chat {
        let name = helpers::player_name_or_empty(world, sender_oid);
        audit::record(
            audit::Category::Chat,
            json!({
                "chat_type": format!("{chat_type:?}"),
                "char_name": name,
                "oid": sender_oid,
                "target": pkt.target,
                "text": pkt.text,
            }),
        );
    }

    // Every item the speaker shift-clicked into the line is published, the
    // one gate `RequestExRqItemLink` checks. A link to an item the speaker
    // does not own drops the whole line.
    if has_item_link && !parse_and_publish_item(world, sender_oid, &pkt.text) {
        return;
    }

    // `ON_PLAYER_CHAT` listeners may rewrite the line here; no script on this
    // dist registers one.

    // `UseChatFilter`: the published links above were matched against the
    // raw line, everyone hears the filtered one.
    if let Some(filtered) = world.cfg.chat_filter.filter(&pkt.text) {
        pkt.text = filtered;
    }

    let text = pkt.text.as_str();
    let share = pkt.share_location;
    match chat_type {
        ChatType::General => chat_general(world, client_id, sender_oid, text, share),
        ChatType::Shout => chat_shout(world, client_id, sender_oid, text, share),
        ChatType::Trade => chat_trade(world, client_id, sender_oid, text, share),
        ChatType::Whisper => {
            chat_whisper(world, client_id, sender_oid, pkt.target.as_deref(), text)
        }
        ChatType::Party => chat_party(world, client_id, sender_oid, text, share),
        ChatType::Clan => chat_clan(world, client_id, sender_oid, text, share),
        ChatType::Alliance => alliance_chat(world, client_id, sender_oid, text, share),
        ChatType::PartyMatchRoom => {
            chat_party_match_room(world, client_id, sender_oid, text, share)
        }
        ChatType::PartyroomCommander | ChatType::PartyroomAll => {
            chat_command_channel(world, client_id, sender_oid, chat_type, text, share)
        }
        ChatType::HeroVoice => hero_voice(world, client_id, sender_oid, text, share),
        ChatType::World => world_chat(world, client_id, sender_oid, text, share),
        ChatType::Universal => chat_universal(world, client_id, sender_oid, text, share),
        ChatType::PetitionPlayer | ChatType::PetitionGm => {
            chat_petition(world, client_id, sender_oid, chat_type, text)
        }
        _ => tracing::info!(
            "No handler registered for ChatType: {} Player: {sender_oid}",
            pkt.chat_type
        ),
    }
}

/// The handlers' own `isChatBanned() && BAN_CHAT_CHANNELS.contains(type)`.
/// `Say2` has already dropped a banned speaker's line unless it opens with
/// `.`, so this answers only those lines.
fn refuse_chat_banned(world: &World, client_id: u32, oid: i32, chat_type: ChatType) -> bool {
    if super::super::moderation::punishment::is_chat_banned(world, oid)
        && world.cfg.chat_filter.ban_chat_channels.contains(&chat_type)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::CHAT_BAN_TIME_WILL_INCREASE);
        return true;
    }
    false
}

/// The handlers' `JAIL_DISABLE_CHAT && isJailed() && !isGM()`: sm 147. On
/// Whisper, Shout, Trade and Hero voice it is unreachable, since `Say2`'s own
/// jail gate already took every jailed speaker there, GM or not.
fn refuse_jailed(world: &World, client_id: u32, oid: i32) -> bool {
    if world.cfg.general.jail_disable_chat
        && world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.jailed && !p.is_gm(&world.data))
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED);
        return true;
    }
    false
}

/// `level < MinimumChatLevel && !isGM()`: the channel's own sm with the
/// level. `MinimumChatLevel` is 0 on this dist.
fn refuse_below_chat_level(world: &World, client_id: u32, oid: i32, sm: i16) -> bool {
    let min = world.cfg.general.minimum_chat_level;
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.level < min && !p.is_gm(&world.data))
    {
        helpers::send_sm_to_client(world, client_id, sm, &[server_packets::SmParam::Int(min)]);
        return true;
    }
    false
}

fn name_of(world: &World, oid: i32) -> String {
    helpers::player_name_or_empty(world, oid)
}

pub(crate) fn say_packet(
    world: &World,
    oid: i32,
    chat_type: ChatType,
    name: &str,
    text: &str,
    share: bool,
) -> Vec<u8> {
    server_packets::creature_say(
        oid,
        chat_type,
        name,
        text,
        None,
        say_tail(world, oid, chat_type, share),
    )
}

/// `ChatGeneral`'s voiced-command split: with more than one token the command
/// is the first token past the `.` and the params everything after the
/// separator that follows it (one character, as `substring(length + 2)`
/// takes); with one token the command is the whole rest of the line and the
/// params absent (Java passes the whisper target, which is null here).
pub(crate) fn split_voiced(text: &str) -> (&str, Option<&str>) {
    let java_ws = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let rest = &text[1..];
    if text.split(java_ws).filter(|t| !t.is_empty()).count() > 1 {
        let first = text.split(java_ws).find(|t| !t.is_empty()).unwrap_or("");
        let command = &first[1..];
        // `text.substring(command.length() + 2)`: past the `.`, the command
        // and one separator.
        let skip = 1 + command.len();
        let params = text[skip..]
            .char_indices()
            .nth(1)
            .map_or("", |(i, _)| &text[skip + i..]);
        (command, Some(params))
    } else {
        (rest, None)
    }
}

/// Port of `handlers/chat/channels/ChatGeneral`: a `.` line runs a voiced
/// command when one is registered and is never said; otherwise everyone
/// within 1250 (3D, same instance) hears it, and the speaker.
fn chat_general(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    if text.starts_with('.') {
        let (command, params) = split_voiced(text);
        if use_voiced_command(world, client_id, oid, command, params) {
            return;
        }
    }
    if refuse_chat_banned(world, client_id, oid, ChatType::General)
        || refuse_below_chat_level(
            world,
            client_id,
            oid,
            sm_ids::GENERAL_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1,
        )
    {
        return;
    }
    if share && !charge_share_location(world, client_id, oid) {
        return;
    }
    // `getAppearance().getVisibleName()`: the Olympiad's hidden names and the
    // transformations that rename a player are not ported, so it is the name.
    let name = name_of(world, oid);
    let say = say_packet(world, oid, ChatType::General, &name, text, share);
    // `!BlockList.isBlocked(player, activeChar)`: the listener's list.
    let listeners: Vec<i32> = helpers::visible_players_in_range(world, oid, GENERAL_CHAT_RANGE)
        .into_iter()
        .filter(|&p| !block_list::is_blocked(world, p, oid))
        .collect();
    // `FACTION_SPECIFIC_CHAT`: the other side hears the line scrambled.
    let (heard, scrambled): (Vec<i32>, Vec<i32>) = if faction_chat(world) {
        listeners
            .into_iter()
            .partition(|&p| !faction::opposed(world, oid, p))
    } else {
        (listeners, Vec::new())
    };
    if !scrambled.is_empty() {
        let random = randomize(world, text);
        let say_random = say_packet(world, oid, ChatType::General, &name, &random, share);
        send_line(world, oid, &say_random, share, &scrambled);
    }
    send_line(world, oid, &say, share, &heard);
    // `activeChar.sendPacket(cs)`: the speaker last.
    send_line(world, oid, &say, share, &[oid]);
}

/// `MapRegionData.getMapRegionLocId`: the speaker's map region's location
/// id, 0 off the map.
fn map_region_loc_id(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Position>(&oid)
        .and_then(|pos| world.data.map_region.region_at(pos.x, pos.y))
        .map_or(0, |r| r.loc_id)
}

fn online_players(world: &World) -> Vec<i32> {
    world
        .clients
        .values()
        .filter_map(|cs| match cs {
            ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        })
        .collect()
}

/// The `ON` branch of `ChatShout` and `ChatTrade`: everyone on the speaker's
/// map region in the same instance. Shout also drops a listener the speaker
/// blocks; Trade reads the listener's list only.
fn region_listeners(world: &World, oid: i32, both_ways: bool) -> Vec<i32> {
    let region = map_region_loc_id(world, oid);
    let instance = helpers::instance_of(world, oid);
    online_players(world)
        .into_iter()
        .filter(|&p| {
            map_region_loc_id(world, p) == region
                && !block_list::is_blocked(world, p, oid)
                && helpers::instance_of(world, p) == instance
                && !(both_ways && block_list::is_blocked(world, oid, p))
                && (!faction_chat(world) || faction::same_side(world, oid, p))
        })
        .collect()
}

/// The `GLOBAL` branch: every player but those who block the speaker, behind
/// the `GlobalChat` flood protector (a GM is exempt).
fn global_listeners(
    world: &mut World,
    client_id: u32,
    oid: i32,
    refusal: &str,
) -> Option<Vec<i32>> {
    let is_gm = helpers::is_gm(world, oid);
    if !is_gm
        && !super::super::client::flood::gate(
            world,
            client_id,
            crate::config::flood_protector::FloodAction::GlobalChat,
        )
    {
        helpers::send_message(world, client_id, refusal);
        return None;
    }
    Some(
        online_players(world)
            .into_iter()
            .filter(|&p| {
                !block_list::is_blocked(world, p, oid)
                    && (!faction_chat(world) || faction::same_side(world, oid, p))
            })
            .collect(),
    )
}

/// `DEFAULT_GLOBAL_CHAT == ON || (== GM && isGM())`.
fn region_scoped(world: &World, oid: i32) -> bool {
    use crate::config::general::ChatScope;
    match world.cfg.general.global_chat {
        ChatScope::Region => true,
        ChatScope::GmOnly => helpers::is_gm(world, oid),
        _ => false,
    }
}

/// Port of `handlers/chat/channels/ChatShout` (`!`).
fn chat_shout(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    if refuse_chat_banned(world, client_id, oid, ChatType::Shout)
        || refuse_jailed(world, client_id, oid)
        || refuse_below_chat_level(
            world,
            client_id,
            oid,
            sm_ids::SHOUT_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1,
        )
    {
        return;
    }
    if share && !charge_share_location(world, client_id, oid) {
        return;
    }
    let say = say_packet(
        world,
        oid,
        ChatType::Shout,
        &name_of(world, oid),
        text,
        share,
    );
    let listeners = if region_scoped(world, oid) {
        region_listeners(world, oid, true)
    } else if world.cfg.general.global_chat == crate::config::general::ChatScope::Global {
        // The fee above is already paid when the flood protector refuses.
        match global_listeners(world, client_id, oid, "Do not spam shout channel.") {
            Some(l) => l,
            None => return,
        }
    } else {
        return;
    };
    send_line(world, oid, &say, share, &listeners);
}

/// Port of `handlers/chat/channels/ChatTrade` (`+`). Two quirks kept: the
/// level gate is a literal 20 with no GM escape, and the region branch reads
/// **`GlobalChat`**, not `TradeChat` (only the `GLOBAL` branch reads
/// `TradeChat`), so `TradeChat = OFF` with `GlobalChat = ON` still sends trade
/// lines to the region.
fn chat_trade(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    if refuse_chat_banned(world, client_id, oid, ChatType::Trade)
        || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.level < TRADE_CHAT_MIN_LEVEL)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::TRADE_CHAT_CANNOT_BE_USED_BELOW_LEVEL_S1,
            &[server_packets::SmParam::Int(TRADE_CHAT_MIN_LEVEL)],
        );
        return;
    }
    if share && !charge_share_location(world, client_id, oid) {
        return;
    }
    let say = say_packet(
        world,
        oid,
        ChatType::Trade,
        &name_of(world, oid),
        text,
        share,
    );
    let listeners = if region_scoped(world, oid) {
        region_listeners(world, oid, false)
    } else if world.cfg.general.trade_chat == crate::config::general::ChatScope::Global {
        match global_listeners(world, client_id, oid, "Do not spam trade channel.") {
            Some(l) => l,
            None => return,
        }
    } else {
        return;
    };
    send_line(world, oid, &say, share, &listeners);
}

/// `World.getPlayer(name)`: an online player or an offline shop, by name in
/// any case.
pub(crate) fn player_by_name(world: &World, name: &str) -> Option<i32> {
    super::super::party::find_player_by_name(world, name)
        .map(|(_, oid)| oid)
        .or_else(|| {
            world.offline_traders.keys().copied().find(|oid| {
                world
                    .objects
                    .get_component::<Player>(oid)
                    .is_some_and(|p| p.name.eq_ignore_ascii_case(name))
            })
        })
}

/// Java `Player.isSilenceMode(playerObjId)`: a silenced player refuses
/// whispers, except from those they whispered while `SilenceModeExclude` is on.
fn is_silence_mode_for(world: &World, oid: i32, from: i32) -> bool {
    let silence = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.silence);
    if world.cfg.character.silence_mode_exclude && silence {
        return world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| !p.silence_mode_excluded.contains(&from));
    }
    silence
}

/// Port of `handlers/chat/channels/ChatWhisper` (`"`).
fn chat_whisper(world: &mut World, client_id: u32, oid: i32, target: Option<&str>, text: &str) {
    if refuse_chat_banned(world, client_id, oid, ChatType::Whisper)
        || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    let Some(target) = target else {
        return;
    };
    if whisper_fake_player(world, client_id, oid, target, text) {
        return;
    }
    let receiver = player_by_name(world, target);
    let Some(receiver) = receiver.filter(|&r| !is_silence_mode_for(world, r, oid)) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return;
    };
    let sender_gm = helpers::is_gm(world, oid);
    let (receiver_name, receiver_jailed) = world
        .objects
        .get_component::<Player>(&receiver)
        .map_or((String::new(), false), |p| (p.name.clone(), p.jailed));
    if world.cfg.general.jail_disable_chat && receiver_jailed && !sender_gm {
        helpers::send_message(world, client_id, "Player is in jail.");
        return;
    }
    if super::super::moderation::punishment::is_chat_banned(world, receiver) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return;
    }
    let Some(receiver_cid) = helpers::client_for_player(world, receiver) else {
        helpers::send_message(world, client_id, "Player is in offline mode.");
        return;
    };
    if faction_chat(world) && faction::opposed(world, oid, receiver) {
        helpers::send_message(world, client_id, "Player belongs to the opposing faction.");
        return;
    }
    // A player below `MinimumChatLevel` may answer a whisper but not start one.
    let min = world.cfg.general.minimum_chat_level;
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.level < min && !p.whisperers.contains(&receiver) && !sender_gm)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::WHISPER_CANNOT_BE_INITIATED_BELOW_LEVEL_S1,
            &[server_packets::SmParam::Int(min)],
        );
        return;
    }
    if block_list::is_blocked(world, receiver, oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return;
    }
    // A silenced sender lets the receiver whisper back.
    let sender_silenced = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.silence);
    if world.cfg.character.silence_mode_exclude
        && sender_silenced
        && let Some(p) = world.objects.get_component_mut::<Player>(&oid)
    {
        p.silence_mode_excluded.push(receiver);
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&receiver)
        && !p.whisperers.contains(&oid)
    {
        p.whisperers.push(oid);
    }
    let (sender_name, sender_level) = world
        .objects
        .get_component::<Player>(&oid)
        .map_or((String::new(), 0), |p| (p.name.clone(), p.level));
    let mask = whisper_relation_mask(world, oid, receiver);
    let tail = player_say_tail(world, oid, ChatType::Whisper);
    helpers::send_to_client(
        world,
        receiver_cid,
        server_packets::creature_say(
            oid,
            ChatType::Whisper,
            &sender_name,
            text,
            Some((mask, sender_level)),
            tail,
        ),
    );
    helpers::send_to_client(
        world,
        client_id,
        server_packets::creature_say(
            oid,
            ChatType::Whisper,
            &format!("->{receiver_name}"),
            text,
            Some((mask, sender_level)),
            tail,
        ),
    );
}

/// Port of `handlers/chat/channels/ChatParty` (`#`): the party's members who
/// do not block the speaker, the speaker included.
fn chat_party(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    let Some(members) = super::super::party::party_members(world, oid) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_PARTY);
        return;
    };
    if refuse_chat_banned(world, client_id, oid, ChatType::Party)
        || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    if share && !charge_share_location(world, client_id, oid) {
        return;
    }
    let say = say_packet(
        world,
        oid,
        ChatType::Party,
        &name_of(world, oid),
        text,
        share,
    );
    let listeners: Vec<i32> = members
        .into_iter()
        .filter(|&m| !block_list::is_blocked(world, m, oid))
        .collect();
    send_line(world, oid, &say, share, &listeners);
}

/// Port of `handlers/chat/channels/ChatClan` (`@`): the clan's online members
/// who do not block the speaker (`broadcastCSToOnlineMembers`).
fn chat_clan(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    let clan_id = clan_of_or_zero(world, oid);
    if clan_id == 0 || !world.clans.contains_key(&clan_id) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_CLAN);
        return;
    }
    if refuse_chat_banned(world, client_id, oid, ChatType::Clan)
        || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    if share && !charge_share_location(world, client_id, oid) {
        return;
    }
    let say = say_packet(
        world,
        oid,
        ChatType::Clan,
        &name_of(world, oid),
        text,
        share,
    );
    let listeners: Vec<i32> = clan_member_ids(world, &[clan_id])
        .into_iter()
        .filter(|&m| !block_list::is_blocked(world, m, oid))
        .collect();
    send_line(world, oid, &say, share, &listeners);
}

/// Port of `handlers/chat/channels/ChatPartyMatchRoom`: every member of the
/// speaker's matching room, no block list. The location rides along without
/// the fee or the place check, as in Java.
fn chat_party_match_room(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    let Some(room_id) = world.matching_rooms.room_id_of(oid) else {
        return;
    };
    if refuse_chat_banned(world, client_id, oid, ChatType::PartyMatchRoom)
        || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    let say = say_packet(
        world,
        oid,
        ChatType::PartyMatchRoom,
        &name_of(world, oid),
        text,
        share,
    );
    let mut members = world
        .matching_rooms
        .get(room_id)
        .map(|r| r.all_members())
        .unwrap_or_default();
    if faction_chat(world) {
        members.retain(|&m| faction::same_side(world, oid, m));
    }
    send_line(world, oid, &say, share, &members);
}

/// Ports of `ChatPartyRoomCommander` (only the command channel's leader) and
/// `ChatPartyRoomAll` (any party leader in the channel). Anyone else is
/// ignored in silence. Every channel member who does not block the speaker
/// hears it; the location rides along free.
fn chat_command_channel(
    world: &mut World,
    client_id: u32,
    oid: i32,
    chat_type: ChatType,
    text: &str,
    share: bool,
) {
    use super::super::party::command_channel;
    let Some(party_id) = command_channel::party_id_of(world, oid) else {
        return;
    };
    let Some(cc_id) = command_channel::cc_id_of_party(world, party_id) else {
        return;
    };
    let may_speak = if chat_type == ChatType::PartyroomCommander {
        world
            .command_channels
            .get(&cc_id)
            .is_some_and(|cc| cc.is_leader(oid))
    } else {
        world
            .parties
            .get(&party_id)
            .is_some_and(|p| p.is_leader(oid))
    };
    if !may_speak {
        return;
    }
    if refuse_chat_banned(world, client_id, oid, chat_type) || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    let say = say_packet(world, oid, chat_type, &name_of(world, oid), text, share);
    let members: Vec<i32> = command_channel::cc_members(world, cc_id)
        .into_iter()
        .filter(|&m| !block_list::is_blocked(world, m, oid))
        .collect();
    send_line(world, oid, &say, share, &members);
}

/// Port of `handlers/chat/channels/ChatPetition`: a consultation line to both
/// sides of the speaker's petition.
fn chat_petition(world: &mut World, client_id: u32, oid: i32, chat_type: ChatType, text: &str) {
    if refuse_chat_banned(world, client_id, oid, chat_type) || refuse_jailed(world, client_id, oid)
    {
        return;
    }
    if !world.petitions.is_player_in_consultation(oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_ARE_NOT_IN_THE_GLOBAL_SUPPORT_CHAT,
        );
        return;
    }
    super::super::moderation::petition::send_active_petition_message(world, oid, text);
}

/// Port of `handlers/chat/channels/ChatUniversal`: premium accounts only,
/// server-wide, behind the world chat's interval in a map of its own. No
/// quota and no chat-ban check. Two quirks kept: a speaker without premium is
/// told they lack L-Coins, and the reuse window exempts a GM where world
/// chat's does not.
fn chat_universal(world: &mut World, client_id: u32, oid: i32, text: &str, share: bool) {
    if !super::super::admin::premium::has_premium_status(world, oid) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS);
        return;
    }
    let now = commons::util::now_millis();
    world.universal_chat_reuse.retain(|_, until| *until >= now);
    if refuse_jailed(world, client_id, oid) {
        return;
    }
    if share && !share_location_allowed(world, client_id, oid) {
        return;
    }
    let interval_secs = world.cfg.general.world_chat_interval_secs;
    if interval_secs > 0
        && !helpers::is_gm(world, oid)
        && let Some(&until) = world.universal_chat_reuse.get(&oid)
        && until > now
    {
        let remaining = ((until - now) / 1000) as i32;
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_S1_SEC_UNTIL_YOU_ARE_ABLE_TO_USE_WORLD_CHAT,
            &[server_packets::SmParam::Int(remaining)],
        );
        return;
    }
    if share {
        pay_share_location(world, client_id, oid);
    }
    let say = say_packet(
        world,
        oid,
        ChatType::Universal,
        &name_of(world, oid),
        text,
        share,
    );
    // `activeChar.isNotBlocked(player)` reads the listener's list.
    let listeners: Vec<i32> = online_players(world)
        .into_iter()
        .filter(|&p| block_list::is_not_blocked(world, p, oid))
        .collect();
    send_line(world, oid, &say, share, &listeners);
    if interval_secs > 0 {
        world
            .universal_chat_reuse
            .insert(oid, now + interval_secs * 1000);
    }
}

/// `ChatTrade`'s own level gate — a literal 20 in Java, unrelated to
/// `MinimumChatLevel`, and with no counterpart on Shout.
const TRADE_CHAT_MIN_LEVEL: i32 = 20;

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
    // `ExWorldChatCnt`: with VIP on, only a tier above 0 shows points. The
    // chat itself does not check the tier.
    if world.cfg.vip.enabled && crate::game_loop::character::vip::tier_of(world, player_oid) <= 0 {
        return 0;
    }
    let used = get_used_world_chat(world, player_oid);
    (world_chat_points(world, player_oid) - used).max(0)
}

/// Java `Player.getWorldChatPoints()`: `(int) ((WorldChatPointsPerDay +
/// getAdd(WORLD_CHAT_POINTS, 0)) * getMul(WORLD_CHAT_POINTS, 1))`.
pub(crate) fn world_chat_points(world: &World, player_oid: i32) -> i32 {
    use crate::game_loop::helpers::{stat_add, stat_mul};
    use crate::model::stats::Stat;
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
/// With `FACTION_SPECIFIC_CHAT`, the line goes to the speaker's side's player
/// map only: nobody hears a speaker of no side.
fn world_chat(world: &mut World, client_id: u32, sender_oid: i32, text: &str, share: bool) {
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

    if refuse_chat_banned(world, client_id, sender_oid, ChatType::World)
        || refuse_jailed(world, client_id, sender_oid)
    {
        return;
    }

    let used = get_used_world_chat(world, sender_oid);
    if used >= world_chat_points(world, sender_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_SPENT_YOUR_WORLD_CHAT_QUOTA_FOR_THE_DAY,
        );
        return;
    }
    // The share checks come before the reuse window, the fee after it.
    if share && !share_location_allowed(world, client_id, sender_oid) {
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
    if share {
        pay_share_location(world, client_id, sender_oid);
    }

    // Java `activeChar.isNotBlocked(player)` — despite reading as "the speaker
    // is not blocked", `isNotBlocked` resolves against **`player`'s** list
    // (`!player.getBlockList().isBlockAll() &&
    // !player.getBlockList().isInBlockList(this)`), so it is the listener's
    // list here exactly as on every other channel. The method name is the trap.
    let say = say_packet(
        world,
        sender_oid,
        ChatType::World,
        &name_of(world, sender_oid),
        text,
        share,
    );
    let audience: Vec<i32> = if faction_chat(world) {
        let mut side = Vec::new();
        if faction::is_good(world, sender_oid) {
            side.extend(world.faction_good_players.iter().copied());
        }
        if faction::is_evil(world, sender_oid) {
            side.extend(world.faction_evil_players.iter().copied());
        }
        side
    } else {
        online_players(world)
    };
    let listeners: Vec<i32> = audience
        .into_iter()
        .filter(|&oid| block_list::is_not_blocked(world, oid, sender_oid))
        .collect();
    send_line(world, sender_oid, &say, share, &listeners);

    // Spend the point, then tell the speaker what is left. Java writes the
    // variable through `setWorldChatUsed`, which the memory-first autosave
    // flushes with the rest of the character.
    helpers::set_player_var_int(
        world,
        sender_oid,
        crate::model::components::player::WORLD_CHAT_USED,
        used + 1,
    );
    let left = world_chat_points_left(world, sender_oid);
    helpers::send_to_client(world, client_id, server_packets::ex_world_chat_cnt(left));
    if interval_secs > 0 {
        world
            .world_chat_reuse
            .insert(sender_oid, now + interval_secs * 1000);
    }
}

/// Port of `handlers/chat/channels/ChatHeroVoice` — the hero channel (`%`):
/// server-wide, heroes only, one line per ten seconds. With
/// `FACTION_SPECIFIC_CHAT` only the speaker's own side hears it.
fn hero_voice(world: &mut World, client_id: u32, sender_oid: i32, text: &str, share: bool) {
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
    if refuse_chat_banned(world, client_id, sender_oid, ChatType::HeroVoice)
        || refuse_jailed(world, client_id, sender_oid)
    {
        return;
    }
    // `canUseHeroVoice()` — the one chat channel this dist rate-limits
    // (`FloodProtectorHeroVoiceInterval = 100` ticks, the ten seconds the
    // refusal line names). Java answers with `sendMessage(String)`, a literal
    // line, reproduced verbatim. `flood::gate` carries Java's GM exemption.
    if !super::super::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::HeroVoice,
    ) {
        helpers::send_message(
            world,
            client_id,
            "Action failed. Heroes are only able to speak in the global channel once every 10 seconds.",
        );
        return;
    }
    // `!BlockList.isBlocked(player, activeChar)` — the *listener's* list, one
    // way only, speaker included (`World.getPlayers` is everyone). The
    // location is shared for free, as in Java.
    let say = say_packet(
        world,
        sender_oid,
        ChatType::HeroVoice,
        &name_of(world, sender_oid),
        text,
        share,
    );
    let listeners: Vec<i32> = online_players(world)
        .into_iter()
        .filter(|&oid| !block_list::is_blocked(world, oid, sender_oid))
        .filter(|&oid| !faction_chat(world) || faction::same_side(world, sender_oid, oid))
        .collect();
    send_line(world, sender_oid, &say, share, &listeners);
}

/// `FACTION_SYSTEM_ENABLED && FACTION_SPECIFIC_CHAT`.
fn faction_chat(world: &World) -> bool {
    world.cfg.faction.enabled && world.cfg.faction.specific_chat
}

/// `ChatRandomizer.randomize`: a line the other side hears. Letters become
/// random letters, space, comma and dot stay, anything else becomes a digit
/// or `/:;<=>?@`. Java's `Rnd.get(96, 123)` and `Rnd.get(64, 91)` are
/// inclusive, so `` ` ``, `{`, `@` and `[` turn up among the letters.
fn randomize(world: &mut World, text: &str) -> String {
    let pick = |lo: u32, hi: u32| {
        char::from_u32(lo + world.roll((hi - lo + 1) as i32) as u32).unwrap_or(' ')
    };
    text.chars()
        .map(|c| match c as u32 {
            97..=122 => pick(96, 123),
            65..=90 => pick(64, 91),
            32 | 44 | 46 => c,
            _ => pick(47, 64),
        })
        .collect()
}

/// Port of `handlers/chat/channels/ChatAlliance` — every online member of
/// every clan in the speaker's alliance, with no block list.
fn alliance_chat(world: &mut World, client_id: u32, sender_oid: i32, text: &str, share: bool) {
    let clan_id = clan_of_or_zero(world, sender_oid);
    let ally_id = world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
    if ally_id == 0 {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_AN_ALLIANCE);
        return;
    }
    if refuse_chat_banned(world, client_id, sender_oid, ChatType::Alliance)
        || refuse_jailed(world, client_id, sender_oid)
    {
        return;
    }
    if share && !charge_share_location(world, client_id, sender_oid) {
        return;
    }
    let say = say_packet(
        world,
        sender_oid,
        ChatType::Alliance,
        &name_of(world, sender_oid),
        text,
        share,
    );
    let clans = super::super::clans::alliance::ally_clan_ids(world, ally_id);
    let members = clan_member_ids(world, &clans);
    send_line(world, sender_oid, &say, share, &members);
}

/// The members of these clans, online or not ([`send_line`] skips the
/// offline ones).
fn clan_member_ids(world: &World, clan_ids: &[i32]) -> Vec<i32> {
    clan_ids
        .iter()
        .filter_map(|id| world.clans.get(id))
        .flat_map(|c| c.members.iter().map(|m| m.char_id))
        .collect()
}

/// [`player_say_tail`] with the share flag.
fn say_tail(
    world: &World,
    sender: i32,
    chat_type: ChatType,
    share: bool,
) -> Option<server_packets::PlayerSayTail> {
    player_say_tail(world, sender, chat_type).map(|t| server_packets::PlayerSayTail {
        shared_location: share,
        ..t
    })
}

/// Send one chat line to each online recipient. A shared location gets a new
/// `SharedTeleportManager` id per recipient, at the speaker's position, as
/// Java's `CreatureSay.writeImpl` takes one each time it is written.
fn send_line(world: &mut World, sender_oid: i32, say: &[u8], share: bool, recipients: &[i32]) {
    if !share {
        for &oid in recipients {
            helpers::send_to_player(world, oid, say.to_vec());
        }
        return;
    }
    let name = world
        .objects
        .get_component::<Player>(&sender_oid)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let Some(pos) = world
        .objects
        .get_component::<Position>(&sender_oid)
        .copied()
    else {
        return;
    };
    for &oid in recipients {
        if helpers::client_for_player(world, oid).is_none() {
            continue;
        }
        let id = world.shared_teleports.next_id(&name, (pos.x, pos.y, pos.z));
        let mut line = say.to_vec();
        server_packets::stamp_shared_location(&mut line, id);
        helpers::send_to_player(world, oid, line);
    }
}

/// The share-location gates of the paying channels: enough L-Coins, then a
/// place a location may be shared from. Sends the refusal.
fn share_location_allowed(world: &World, client_id: u32, sender_oid: i32) -> bool {
    if inventory::count_of(world, sender_oid, crate::data::item_data::LCOIN_ID)
        < world.cfg.general.share_location_lcoin_cost
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS);
        return false;
    }
    if super::super::space::teleport_list::cannot_share_location(world, sender_oid) {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::LOCATION_CANNOT_BE_SHARED_SINCE_THE_CONDITIONS_ARE_NOT_MET,
        );
        return false;
    }
    true
}

/// `destroyItemByItemId(FEE, LCOIN_ID, SHARING_LOCATION_COST, …, true)`.
fn pay_share_location(world: &mut World, client_id: u32, sender_oid: i32) {
    let cost = world.cfg.general.share_location_lcoin_cost;
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        sender_oid,
        crate::data::item_data::LCOIN_ID,
        cost,
        true,
    );
}

/// The checks and the fee in one, for the channels that do both together.
fn charge_share_location(world: &mut World, client_id: u32, sender_oid: i32) -> bool {
    if !share_location_allowed(world, client_id, sender_oid) {
        return false;
    }
    pay_share_location(world, client_id, sender_oid);
    true
}

/// The `CreatureSay` tail for `sender` speaking on `chat_type`, `None` when the
/// sender is not a player. Mentoring and character styles are not ported, so
/// the mentee flag and the background are those of a player with none.
pub(crate) fn player_say_tail(
    world: &World,
    sender: i32,
    chat_type: ChatType,
) -> Option<server_packets::PlayerSayTail> {
    if !world.objects.has_component::<Player>(&sender) {
        return None;
    }
    let clan = world.clans.get(&clan_of_or_zero(world, sender));
    Some(server_packets::PlayerSayTail {
        clan_chat: clan.is_some() && matches!(chat_type, ChatType::Clan | ChatType::Alliance),
        rank_tier: world.char_ranking.chat_tier(sender),
        castle_id: clan.map_or(0, |c| c.castle_id as u8),
        ..Default::default()
    })
}

/// `ChatWhisper`'s fake player branch: a whisper to a fake player's name is
/// answered by the chat manager (`FakePlayerChat`), refused (`FakePlayerChat`
/// off) or reported offline (not talkable). `false` when the name is no fake
/// player's.
fn whisper_fake_player(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    target_name: &str,
    text: &str,
) -> bool {
    use crate::game_loop::npc::fake_player;
    let Some(name) = fake_player::proper_name(world, target_name) else {
        return false;
    };
    if fake_player::talkable_name(world, target_name).is_none() {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return true;
    }
    if !world.cfg.fake_players.chat {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return true;
    }
    // `new CreatureSay(activeChar, null, "->" + name, …)`: no receiver, so
    // the relation mask is only the GM bit.
    let (gm, level) = world
        .objects
        .get_component::<Player>(&sender_oid)
        .map_or((false, 0), |p| (p.is_gm(&world.data), p.level));
    let mask = if gm { 0x10 } else { 0 };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::creature_say(
            sender_oid,
            ChatType::Whisper,
            &format!("->{name}"),
            text,
            Some((mask, level)),
            player_say_tail(world, sender_oid, ChatType::Whisper),
        ),
    );
    fake_player::manage_chat(world, sender_oid, &name, text);
    true
}

/// `CreatureSay(sender, receiver, …)`'s relation mask, as the receiver sees
/// the sender: 0x01 a friend on the receiver's list, 0x02 the same clan, 0x04
/// mentor and mentee (mentoring is PLAN E13 batch 6, so never set yet), 0x08
/// the same alliance, 0x10 a GM sender (the client then hides the level).
fn whisper_relation_mask(world: &World, sender_oid: i32, receiver_oid: i32) -> u8 {
    let mut mask = 0;
    if helpers::is_friend(world, receiver_oid, sender_oid) {
        mask |= 0x01;
    }
    let receiver_clan = clan_of_or_zero(world, receiver_oid);
    if receiver_clan > 0 && receiver_clan == clan_of_or_zero(world, sender_oid) {
        mask |= 0x02;
    }
    let ally = |oid| {
        world
            .clans
            .get(&clan_of_or_zero(world, oid))
            .map_or(0, |c| c.ally_id)
    };
    let receiver_ally = ally(receiver_oid);
    if receiver_ally > 0 && receiver_ally == ally(sender_oid) {
        mask |= 0x08;
    }
    if helpers::is_gm(world, sender_oid) {
        mask |= 0x10;
    }
    mask
}

/// `SnoopQuit` (0xB4) — the GM closed a snoop window, so both halves of the
/// link come apart (`target.removeSnooper(player)` +
/// `player.removeSnooped(target)`).
///
/// Java takes the *snooped* player's object id off the wire and looks them up
/// in the world; a target who has since logged out leaves the GM's own
/// `snooped` entry behind, which is Java's behaviour and harmless — the entry
/// is only ever read to find live listeners.
pub(crate) fn handle_snoop_quit(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(gm) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(snooped) = r.read_i32() else {
        return;
    };
    // `World.getPlayer(_snoopID) == null` → return, before either side is
    // touched.
    if !world.objects.has_component::<Player>(&snooped) {
        return;
    }
    if let Some(target) = world.objects.get_component_mut::<Player>(&snooped) {
        target.snoop_listeners.retain(|&oid| oid != gm);
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&gm) {
        p.snooped.retain(|&oid| oid != snooped);
    }
}

/// Java `CreatureSay.runImpl` → `Player.broadcastSnoop`: every `CreatureSay`
/// a player **receives** (their own lines, other players', announcements) is
/// passed to each GM snooping them, followed by a `Snoop` naming the snooped
/// player. Called as the packet goes out (`helpers::send_to_client` and the
/// world broadcast).
///
/// The forwarded line goes through the same step for the GM, so a GM who is
/// snooped in turn passes it on. Java recurses forever on a cycle (two GMs
/// snooping each other); the port stops at a GM already in the chain.
pub(crate) fn relay_to_snoopers(world: &World, client_id: u32, packet: &[u8]) {
    if packet.first() != Some(&server_packets::opcodes::SAY2) {
        return;
    }
    let Some(receiver) = world.player_oid(client_id) else {
        return;
    };
    relay_chain(world, receiver, packet, &mut vec![receiver]);
}

fn relay_chain(world: &World, receiver: i32, packet: &[u8], chain: &mut Vec<i32>) {
    let (listeners, receiver_name) = match world.objects.get_component::<Player>(&receiver) {
        Some(p) if !p.snoop_listeners.is_empty() => (p.snoop_listeners.clone(), p.name.clone()),
        _ => return,
    };
    let Some((chat_type, speaker, text)) = decode_creature_say(packet) else {
        return;
    };
    let snoop = server_packets::snoop(receiver, &receiver_name, chat_type, &speaker, &text);
    for gm in listeners {
        if chain.contains(&gm) {
            continue;
        }
        let Some(cid) = helpers::client_for_player(world, gm) else {
            continue;
        };
        if let Some(cs) = world.clients.get(&cid) {
            cs.send(packet.to_vec());
        }
        chain.push(gm);
        relay_chain(world, gm, packet, chain);
        helpers::send_to_client(world, cid, snoop.clone());
    }
}

/// The channel, sender name and text of an outgoing `CreatureSay`. The
/// system-message and `NpcString` forms carry no name or text (Java's null
/// fields), so both come back empty for them.
fn decode_creature_say(packet: &[u8]) -> Option<(ChatType, String, String)> {
    let mut r = commons::network::PacketReader::new(packet.get(1..)?);
    let _sender = r.read_i32()?;
    let chat_type = ChatType::from_client_id(r.read_i32()?)?;
    let name = r.read_string().unwrap_or_default();
    if r.read_i32() == Some(-1) {
        let text = r.read_string().unwrap_or_default();
        return Some((chat_type, name, text));
    }
    Some((chat_type, String::new(), String::new()))
}

// ---------------------------------------------------------------------------
// Shift-click item links (`Say2.parseAndPublishItem` + `RequestExRqItemLink`)
// ---------------------------------------------------------------------------

/// Java `Say2.parseAndPublishItem`. Walk every `\x08 … ID=<objectId> … \x08`
/// span in the line, check the speaker really owns that inventory item, and
/// *publish* it — Java sets `Item._published`, the one flag
/// `RequestExRqItemLink` consults before answering a reader's click. Returns
/// false exactly where Java does (an id the speaker does not own, an
/// unparseable id, a link with no closing marker); the caller then drops the
/// whole line, as Java does.
fn parse_and_publish_item(world: &mut World, sender_oid: i32, text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let Some(owned) = world
        .objects
        .get_component::<Inventory>(&sender_oid)
        .map(|inv| inv.items().iter().map(|i| i.object_id).collect::<Vec<_>>())
    else {
        return false;
    };

    let mut publish = Vec::new();
    let mut cursor = 0;
    while let Some(open) = find_char(&chars, ITEM_LINK_MARKER, cursor) {
        // Java `_text.indexOf("ID=", pos1)`: the object id is the only field
        // the server reads out of the markup — everything else (Type, Color,
        // Underline, Title) is client-side decoration.
        let Some(id_at) = find_str(&chars, "ID=", open) else {
            return false;
        };
        let digits_at = id_at + 3;
        let mut pos = digits_at;
        while pos < chars.len() && chars[pos].is_ascii_digit() {
            pos += 1;
        }
        let Ok(object_id) = chars[digits_at..pos]
            .iter()
            .collect::<String>()
            .parse::<i32>()
        else {
            return false;
        };
        if !owned.contains(&object_id) {
            warn!("Say2: object {sender_oid} tried to publish item {object_id} it does not own.");
            return false;
        }
        publish.push(object_id);

        // Java `pos1 = _text.indexOf(8, pos) + 1` with `pos1 == 0` — i.e. no
        // closing marker — logged as an invalid publish message and dropped.
        let Some(close) = find_char(&chars, ITEM_LINK_MARKER, pos) else {
            warn!("Say2: object {sender_oid} sent an item link with no closing marker.");
            return false;
        };
        cursor = close + 1;
    }

    for object_id in publish {
        world.published_items.insert(object_id, sender_oid);
    }
    true
}

/// `chars[from..].position(needle)`, in `char` units — the port of Java's
/// `String.indexOf(int, int)` on a UTF-16 string. Working in chars rather than
/// bytes keeps the offsets valid for non-ASCII item names in the link title.
fn find_char(chars: &[char], needle: char, from: usize) -> Option<usize> {
    chars[from.min(chars.len())..]
        .iter()
        .position(|&c| c == needle)
        .map(|i| i + from)
}

/// Java's `String.indexOf(String, int)`, in `char` units.
fn find_str(chars: &[char], needle: &str, from: usize) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || chars.len() < needle.len() {
        return None;
    }
    (from..=chars.len() - needle.len()).find(|&i| chars[i..i + needle.len()] == needle[..])
}

/// Java `RequestExRqItemLink` (ex `0x1E`): a reader clicked the link in the
/// chat line, so the client asks for the item behind that object id. Java
/// answers `ExRpItemLink` — the same item row `ItemList` writes — for any
/// *published* item; with no answer the client has nothing to show and the
/// link stays a bare "?".
pub(crate) fn handle_request_item_link(world: &World, client_id: u32, body: &[u8]) {
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::InGame(_))
    ) {
        return;
    }
    let Some(object_id) = commons::network::PacketReader::new(body).read_i32() else {
        return;
    };
    // Java's `item.isPublished()` gate: an object id that was never shift-
    // clicked into a chat line is not answered, so a client cannot fish for
    // the contents of someone's inventory by guessing ids.
    if !world.published_items.contains_key(&object_id) {
        return;
    }
    let Some((owner, item, equipped)) = find_published_item(world, object_id) else {
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_rp_item_link(Some(owner), &item, template, equipped),
    );
}

/// Java `World.findObject(objectId)` narrowed to items: the published item is
/// looked up live, so the reader sees its *current* state (enchant, count) and
/// the link keeps working after a trade. Only inventories of loaded players
/// are searched — an item whose owner logged off is gone from the world in
/// Java too, and its `_published` flag died with the `Item` instance. Returns
/// the owner too; an offline trader still counts as online in Java.
fn find_published_item(world: &World, object_id: i32) -> Option<(i32, ItemInstance, bool)> {
    let owners = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied());
    for owner in owners {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            continue;
        };
        if let Some(item) = inv.by_object_id(object_id) {
            let equipped = inv.paperdoll_slot_of(object_id).is_some();
            return Some((owner, *item, equipped));
        }
    }
    None
}

/// The publish flags of a leaving player's items die with them, as Java's
/// per-`Item` `_published` does when the instance is dropped at logout.
pub(crate) fn on_player_leave_world(world: &mut World, player_object_id: i32) {
    world
        .published_items
        .retain(|_, publisher| *publisher != player_object_id);
}

// ---------------------------------------------------------------------------
// `Custom/*.ini` voiced commands (G33 audit)
// ---------------------------------------------------------------------------

/// Java's `Goldbar` item — what `.deposit` pays out and `.withdraw` consumes.
const GOLDBAR_ITEM_ID: i32 = 3470;
/// Adena.
const ADENA_ITEM_ID: i32 = 57;

/// `handlers/voicedcommandhandlers/Online` — `.online`, the player count.
/// Java's singular/plural split is verbatim; the count is every in-game
/// session, which includes an offline shop still standing (`World.getPlayers`
/// keeps them, and so does the port's `clients` map plus `offline_traders`).
fn handle_voiced_online(world: &World, client_id: u32) {
    let count = world
        .clients
        .values()
        .filter(|cs| matches!(cs, ClientSession::InGame(_)))
        .count()
        + world.offline_traders.len();
    let text = if count > 1 {
        format!("There are {count} players online!")
    } else {
        "There is 1 player online!".to_string()
    };
    helpers::send_message(world, client_id, &text);
}

/// `handlers/voicedcommandhandlers/Banking` — `.bank` explains the rate,
/// `.deposit` turns `BankingAdenaCount` adena into `BankingGoldbarCount`
/// goldbars, `.withdraw` reverses it. Java messages the shortfall rather than
/// refusing silently, and its `updateDatabase()` call is a no-op here: the port
/// is memory-first and the inventory flushes on the next autosave.
fn handle_voiced_banking(world: &mut World, client_id: u32, player_oid: i32, command: &str) {
    let (adena, goldbars) = (world.cfg.banking.adena, world.cfg.banking.goldbars);
    match command {
        "bank" => {
            let text = format!(
                ".deposit ({adena} Adena = {goldbars} Goldbar) / \
                 .withdraw ({goldbars} Goldbar = {adena} Adena)"
            );
            helpers::send_message(world, client_id, &text);
        }
        "deposit" => {
            if inventory::count_of(world, player_oid, ADENA_ITEM_ID) < adena {
                let text = format!(
                    "You do not have enough Adena to convert to Goldbar(s), \
                     you need {adena} Adena."
                );
                helpers::send_message(world, client_id, &text);
                return;
            }
            inventory::take_items(world, client_id, player_oid, ADENA_ITEM_ID, adena);
            inventory::add_inventory_item(world, player_oid, GOLDBAR_ITEM_ID, goldbars);
            let text =
                format!("Thank you, you now have {goldbars} Goldbar(s), and {adena} less adena.");
            helpers::send_message(world, client_id, &text);
        }
        "withdraw" => {
            if inventory::count_of(world, player_oid, GOLDBAR_ITEM_ID) < goldbars {
                let text = format!("You do not have any Goldbars to turn into {adena} Adena.");
                helpers::send_message(world, client_id, &text);
                return;
            }
            inventory::take_items(world, client_id, player_oid, GOLDBAR_ITEM_ID, goldbars);
            inventory::add_inventory_item(world, player_oid, ADENA_ITEM_ID, adena);
            let text =
                format!("Thank you, you now have {adena} Adena, and {goldbars} less Goldbar(s).");
            helpers::send_message(world, client_id, &text);
        }
        _ => {}
    }
}

/// The voiced handlers `MasterHandler` registers, each with its command list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VoicedHandler {
    ExperienceGain,
    Wedding,
    Banking,
    ChatAdmin,
    Offline,
    Online,
    Premium,
    AutoPotion,
    ChangePassword,
    OfflinePlay,
    Lang,
}

/// `VoicedCommandHandler.getHandler`: the handler registered for the command
/// up to its first space. `MasterHandler` registers a handler only when its
/// config allows it; `ExperienceGain` always. `CastleHandler` and
/// `ClanHandler` are commented out of `MasterHandler`.
fn voiced_handler(world: &World, command: &str) -> Option<VoicedHandler> {
    let key = command.split(' ').next().unwrap_or("");
    let cfg = &world.cfg;
    let handler = match key {
        "expoff" | "expon" => VoicedHandler::ExperienceGain,
        "engage" | "divorce" | "gotolove" => VoicedHandler::Wedding,
        "bank" | "withdraw" | "deposit" => VoicedHandler::Banking,
        "banchat" | "chatban" | "unbanchat" | "chatunban" => VoicedHandler::ChatAdmin,
        "offline" | "offlinetrade" | "offline_trade" => VoicedHandler::Offline,
        "online" => VoicedHandler::Online,
        "premium" => VoicedHandler::Premium,
        "apon" | "apoff" | "potionon" | "potionoff" => VoicedHandler::AutoPotion,
        "changepassword" => VoicedHandler::ChangePassword,
        "offlineplay" => VoicedHandler::OfflinePlay,
        "lang" => VoicedHandler::Lang,
        _ => return None,
    };
    let registered = match handler {
        VoicedHandler::ExperienceGain => true,
        VoicedHandler::Wedding => cfg.wedding.enabled,
        VoicedHandler::Banking => cfg.banking.enabled,
        VoicedHandler::ChatAdmin => cfg.custom_npc.chat_admin,
        VoicedHandler::Offline => {
            cfg.offline_trade.enable_offline_command && cfg.offline_trade.any_enabled()
        }
        VoicedHandler::Online => cfg.custom_misc.online_command,
        VoicedHandler::Premium => cfg.premium.enabled,
        VoicedHandler::AutoPotion => cfg.auto_potions.enabled,
        VoicedHandler::ChangePassword => cfg.custom_misc.allow_change_password,
        VoicedHandler::OfflinePlay => cfg.offline_play.enable_command,
        VoicedHandler::Lang => cfg.multilingual.enable && cfg.multilingual.voiced_allow,
    };
    registered.then_some(handler)
}

/// `VoicedCommandHandler.getHandler(command).onCommand(command, player,
/// params)`, from a `.` general-chat line or the `voice .<command>` bypass.
/// `false` when no handler is registered (Java's `vch == null`), in which case
/// a chat line is said aloud.
///
/// The handler gets the command as typed, so `.online ` (a trailing space)
/// finds `Online`, whose `command.equals("online")` then does nothing: the
/// line is still swallowed. `params` is Java's null when absent.
pub(crate) fn use_voiced_command(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    command: &str,
    params: Option<&str>,
) -> bool {
    let Some(handler) = voiced_handler(world, command) else {
        return false;
    };
    match handler {
        VoicedHandler::ExperienceGain => experience_gain(world, client_id, sender_oid, command),
        VoicedHandler::Wedding => {
            super::super::character::wedding::handle_voiced(world, client_id, sender_oid, command)
        }
        VoicedHandler::Banking => handle_voiced_banking(world, client_id, sender_oid, command),
        VoicedHandler::ChatAdmin => {
            handle_voiced_chat_admin(world, client_id, sender_oid, command, params)
        }
        VoicedHandler::Offline => {
            if command == "offline" {
                super::super::commerce::offline_trade::handle_voiced_offline(world, client_id);
            }
        }
        VoicedHandler::Online => {
            if command == "online" {
                handle_voiced_online(world, client_id);
            }
        }
        VoicedHandler::Premium => {
            if command.starts_with("premium") {
                super::super::admin::premium::show_premium_panel(world, client_id, sender_oid);
            }
        }
        VoicedHandler::AutoPotion => {
            super::super::automation::potions::handle_voiced(world, client_id, sender_oid, command)
        }
        VoicedHandler::ChangePassword => change_password(world, client_id, sender_oid, params),
        VoicedHandler::OfflinePlay => super::super::automation::offline_play::handle_voiced(
            world, client_id, sender_oid, command,
        ),
        VoicedHandler::Lang => {
            return super::lang::handle_voiced(world, client_id, sender_oid, params);
        }
    }
    true
}

/// Port of `handlers/chat/commands/voiced/ChangePassword`. Without params it
/// shows `data/html/mods/ChangePassword.htm` (a "404" page when missing),
/// whose button sends `voice .changepassword $oldpass $newpass
/// $repeatnewpass`. With params: all three fields, the repeat matching, and a
/// new password of 3 to 30 chars, then the request goes to the login server,
/// whose `ChangePasswordResponse` carries the outcome back as a message.
fn change_password(world: &World, client_id: u32, oid: i32, params: Option<&str>) {
    let Some(params) = params else {
        let html = crate::data::htm_cache::read_htm_for_client(
            world,
            client_id,
            format!("{}data/html/mods/ChangePassword.htm", world.data.root),
        )
        .unwrap_or_else(|| {
            "<html><body><br><br><center><font color=LEVEL>404:</font> File Not Found</center></body></html>"
                .to_string()
        });
        helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
        return;
    };
    // `StringTokenizer`'s delimiters.
    let mut tokens = params
        .split([' ', '\t', '\n', '\r', '\u{c}'])
        .filter(|t| !t.is_empty());
    let (Some(current), Some(new), Some(repeat)) = (tokens.next(), tokens.next(), tokens.next())
    else {
        helpers::send_message(
            world,
            client_id,
            "Invalid password data! You have to fill all boxes.",
        );
        return;
    };
    if new != repeat {
        helpers::send_message(
            world,
            client_id,
            "The new password doesn't match with the repeated one!",
        );
        return;
    }
    // `String.length()` counts UTF-16 units.
    let len = new.encode_utf16().count();
    if len < 3 {
        helpers::send_message(
            world,
            client_id,
            "The new password is shorter than 3 chars! Please try with a longer one.",
        );
        return;
    }
    if len > 30 {
        helpers::send_message(
            world,
            client_id,
            "The new password is longer than 30 chars! Please try with a shorter one.",
        );
        return;
    }
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return;
    };
    let _ = world
        .login
        .link
        .send(crate::loginlink::LoginLinkCommand::ChangePassword {
            account: p.account.clone(),
            character: p.name.clone(),
            old_pass: current.to_string(),
            new_pass: new.to_string(),
        });
}

/// `PlayerVariables` key of `.expoff`.
pub(crate) const EXPOFF: &str = "EXPOFF";

/// Java `getVariables().getBoolean("EXPOFF", false)`.
pub(crate) fn exp_gain_off(world: &World, oid: i32) -> bool {
    helpers::player_var(world, oid, EXPOFF).is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

/// Port of `handlers/chat/commands/voiced/ExperienceGain`. `.expoff` turns
/// exp gain off and says so; `.expon` turns it back on. Either is silent when
/// already in that state. The flag is the `EXPOFF` variable, which `EnterWorld`
/// reads back at login; [`exp_gain_off`] is what `PlayableStat.addExp`'s
/// listener consults.
fn experience_gain(world: &mut World, client_id: u32, oid: i32, command: &str) {
    if command == "expoff" {
        if !exp_gain_off(world, oid) {
            helpers::set_player_var(world, oid, EXPOFF, "true");
            helpers::send_message(world, client_id, "Experience gain is disabled.");
        }
    } else if command == "expon" && exp_gain_off(world, oid) {
        helpers::set_player_var(world, oid, EXPOFF, "false");
        helpers::send_message(world, client_id, "Experience gain is enabled.");
    }
}

/// `Player.sendSysMessage`: with `GMStartupBuilderHide` a `SYS` line on
/// general chat, otherwise an ordinary message. Both localised.
fn send_sys_message(world: &World, client_id: u32, text: &str) {
    if world.cfg.general.gm_startup_builder_hide {
        let text = match world.player_oid(client_id) {
            Some(oid) => helpers::localised_message(world, oid, text),
            None => text.to_string(),
        };
        helpers::send_to_client(
            world,
            client_id,
            server_packets::creature_say(0, ChatType::General, "SYS", &text, None, None),
        );
    } else {
        helpers::send_message(world, client_id, text);
    }
}

/// Port of `handlers/chat/commands/voiced/ChatAdmin` — `.banchat name
/// [minutes]` and `.unbanchat name`, behind the access-table entry of the
/// command as typed (`banchat`, not `admin_banchat`). Quirks kept: a ban of 0
/// minutes is announced as "forever" but expires at once (`now + 0`), and a
/// target the voiced command's own access entry covers is a "moderator".
fn handle_voiced_chat_admin(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    command: &str,
    params: Option<&str>,
) {
    use crate::model::punishment::{PunishmentAffect, PunishmentType};
    let access = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.access_level)
    };
    if !world
        .data
        .admin
        .has_access(command, access(world, sender_oid))
    {
        return;
    }
    let ban = matches!(command, "banchat" | "chatban");
    if !ban && !matches!(command, "unbanchat" | "chatunban") {
        return;
    }
    let Some(params) = params else {
        let usage = if ban {
            "Usage: .banchat name [minutes]"
        } else {
            "Usage: .unbanchat name"
        };
        send_sys_message(world, client_id, usage);
        return;
    };
    let mut tokens = params.split_whitespace();
    let Some(name) = tokens.next() else {
        return;
    };
    let Some(target) = super::super::mail::char_id_by_name(world, name).filter(|&id| id > 0) else {
        send_sys_message(world, client_id, "Player not found!");
        return;
    };
    let Some(target_name) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.name.clone())
    else {
        send_sys_message(world, client_id, "Player not online!");
        return;
    };
    let banned = super::super::moderation::punishment::is_chat_banned(world, target);
    let me = helpers::player_name_or_empty(world, sender_oid);
    let no_chat = crate::model::skill::abnormal::abnormal_visual_client_id("NO_CHAT");
    if ban {
        let minutes = tokens
            .next()
            .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|t| t.parse::<i32>().ok())
            .unwrap_or(0);
        if banned {
            send_sys_message(world, client_id, "Player is already punished!");
            return;
        }
        if target == sender_oid {
            send_sys_message(world, client_id, "You can't ban yourself!");
            return;
        }
        if helpers::is_gm(world, target) {
            send_sys_message(world, client_id, "You can't ban a GM!");
            return;
        }
        if world.data.admin.has_access(command, access(world, target)) {
            send_sys_message(world, client_id, "You can't ban moderator!");
            return;
        }
        super::super::moderation::punishment::start_punishment(
            world,
            target.to_string(),
            PunishmentAffect::Character,
            PunishmentType::ChatBan,
            commons::util::now_millis() + i64::from(minutes) * 1000 * 60,
            "Chat banned by moderator".into(),
            me.clone(),
        );
        let text = if minutes > 0 {
            format!("Player {target_name} chat banned for {minutes} minutes.")
        } else {
            format!("Player {target_name} chat banned forever.")
        };
        send_sys_message(world, client_id, &text);
        helpers::send_message_to_player(world, target, &format!("Chat banned by moderator {me}"));
        if let Some(ave) = no_chat {
            super::super::admin::effects::set_admin_visual(world, target, ave, true);
            super::super::admin::flags::push_admin_visuals(world, target);
        }
    } else {
        if !banned {
            send_sys_message(world, client_id, "Player is not chat banned!");
            return;
        }
        super::super::moderation::punishment::stop_punishment(
            world,
            &target.to_string(),
            PunishmentAffect::Character,
            PunishmentType::ChatBan,
        );
        send_sys_message(
            world,
            client_id,
            &format!("Player {target_name} chat unbanned."),
        );
        helpers::send_message_to_player(world, target, &format!("Chat unbanned by moderator {me}"));
        if let Some(ave) = no_chat {
            super::super::admin::effects::set_admin_visual(world, target, ave, false);
            super::super::admin::flags::push_admin_visuals(world, target);
        }
    }
}
pub(crate) fn get_used_world_chat(world: &World, player_oid: i32) -> i32 {
    helpers::player_var_int(
        world,
        player_oid,
        crate::model::components::player::WORLD_CHAT_USED,
        0,
    )
}
