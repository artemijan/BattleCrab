//! Port of `clientpackets/Say2` + the `handlers/chathandlers/*` scripts
//! (General/Shout/Trade/Whisper/Party/Clan/Alliance/World/HeroVoice), plus the
//! shift-click item link pair `RequestExRqItemLink`/`ExRpItemLink`.
//!
//! The `handlers/chathandlers/*` scripts live in the **datapack**
//! (`dist/game/data/scripts/`), not under `java/`, and `Say2` reaches them
//! through `ChatHandler` rather than a switch — so a `java/`-only grep for a
//! channel name finds nothing and reads the channel as unimplemented. That is
//! how world chat sat unported behind an enabled config for so long.
//!
//! The guards `Say2` and the handlers apply are ported: the say filter and
//! voiced commands landed with G33's `Custom/*.ini` audit, chat bans with G31,
//! and the jail gate, the olympiad gate and the block-list filter with the
//! 2026-08-07 sweep. Each handler's own ban and jail tests are
//! `handler_refuses`. See PLAN_G10_SOCIAL.md §2/§4 for the original scope, and
//! `game_loop::block_list` for why `isBlocked` must never be read in halves.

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

/// `ChatGeneral`'s `forEachVisibleObjectInRange` radius.
const GENERAL_CHAT_RANGE: f64 = 1250.0;

pub(crate) fn handle_say2(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(sender_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(mut pkt) = cp::social::Say2::read(body) else {
        return;
    };

    // Java disconnects on an unknown type or empty text ("possible packet
    // hack"); we log and drop instead (deliberate deviation — a malformed
    // packet shouldn't kill the session).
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
    // Java: "Allow higher limit if player shift some item (text is longer
    // then)" — a line carrying an item link gets 500 chars instead of 105, and
    // a GM is exempt from both caps. Without the item-link branch every
    // shift-clicked link past the 105th character is swallowed as spam.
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

    // `Config.L2WALKER_PROTECTION` — the L2Walker bot client drives the game by
    // *whispering* its own verbs, so a whisper opening with one is taken as
    // proof of an emulator. Java punishes with `DEFAULT_PUNISH` (`KICK` on this
    // dist) and drops the line.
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

    // Java `Say2`: the curse silences the two *broadcast* channels — a cursed
    // wielder can't hide behind Trade or Shout to bait victims from off-screen.
    // Ordinary/party/clan chat is untouched. Sits *after* the L2Walker check,
    // as in Java, where the emulator kick precedes the cursed-weapon guard.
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

    // Java `Say2`: a chat-banned player can still use `.`-prefixed commands but
    // no ordinary chat gets through (G31). The ban covers **every** channel —
    // Java's `return` is unconditional — and only the *message* varies:
    //   * under a `BlockChat` debuff (the bot-report punishment) the player is
    //     told they were reported as an illegal-program user;
    //   * otherwise the prohibition notice (SM 966, sent without its `$s1`
    //     as Java sends it), but only on a `BanChatChannels` channel. On any
    //     other channel the line vanishes silently.
    //
    // A `.`-line passes here; each channel handler then repeats the ban test
    // (`handler_refuses`), so only a real voiced command gets through.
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

    // Java `Say2`: no chat at all while in a bout or sitting in the queue.
    // Covers **every** channel, party and clan included, and has no GM escape
    // hatch — a GM who registers is silenced like anyone else.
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

    // Java `Say2`'s jail gate, and note how it differs from the *other*
    // `JailDisableChat` check in `world_chat` below — the two are not copies:
    //
    //   * this one covers **four channels only** (whisper, shout, trade, hero
    //     voice). The other channels are closed to a prisoner by their own
    //     handlers (`handler_refuses`, SM 147, GM exempt); only ordinary chat
    //     stays open.
    //   * it has **no GM escape**, where `ChatWorld`'s does — so a jailed GM
    //     may use world chat but not a whisper.
    //   * it answers with `sendMessage(String)`, a literal line, not a
    //     `SystemMessage` — so the text is the server's rather than the
    //     client's, and is reproduced verbatim here.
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

    // Java `Say2`: a GM typing on the petition channel speaks as the GM side.
    let chat_type = if chat_type == ChatType::PetitionPlayer && is_gm {
        ChatType::PetitionGm
    } else {
        chat_type
    };

    let Some(p) = world.objects.get_component::<Player>(&sender_oid) else {
        return;
    };
    let (sender_name, sender_level) = (p.name.clone(), p.level);

    // Java `Say2` `Config.LOG_CHAT`, in the same position: after every filter
    // (chat ban, curse, spam cap, L2Walker) and before the line is delivered,
    // so the audit file holds what was actually said rather than what was
    // attempted. Whisper records the addressee too, as Java's " to <target>".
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

    // Java `Say2`: `if ((_text.indexOf(8) >= 0) && !parseAndPublishItem(...))
    // return;` — every item the speaker shift-clicked into the line is
    // *published*, which is the sole gate `RequestExRqItemLink` checks before
    // answering another player's click on the link. A line that links an item
    // the speaker does not own is dropped whole.
    if has_item_link && !parse_and_publish_item(world, sender_oid, &pkt.text) {
        return;
    }

    // Java `Say2`: `if (Config.USE_SAY_FILTER) checkText();` — the last thing
    // before the channel handler runs, so the *published* item links above are
    // matched against the raw line but everyone hears the filtered one.
    if let Some(filtered) = world.cfg.chat_filter.filter(&pkt.text) {
        pkt.text = filtered;
    }

    match chat_type {
        ChatType::General => {
            // ChatGeneral: the voiced-command lookup first; when it finds
            // nothing, the ban test, then `MinimumChatLevel` (0 on this dist),
            // then everyone within 1250 units + the speaker, under the name
            // they show. No jail test on this channel.
            if voiced_command(world, client_id, sender_oid, &pkt.text) {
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
            let say = server_packets::creature_say(sender_oid, chat_type, &shown, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &shown,
                text: &pkt.text,
            };
            let Some(&from_pos) = world.objects.get_component::<Position>(&sender_oid) else {
                return;
            };
            let Some(&RegionCell(from_region)) =
                world.objects.get_component::<RegionCell>(&sender_oid)
            else {
                return;
            };
            // `EnableFactionSystem` with `EnableFactionChat` (off on the
            // dist): a listener of the other side hears the line scrambled
            // (`ChatRandomizer`). Java scrambles every line; the port only
            // while the split is on.
            let split = faction_split(world);
            let scrambled_text = split.then(|| good_evil::randomize(world, &pkt.text));
            let scrambled = scrambled_text.as_deref().map(|text| {
                server_packets::creature_say(sender_oid, chat_type, &shown, text, None)
            });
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
            // `World.forEachVisibleObjectInRange`: same instance world, and
            // `calculateDistance3D <= 1250` — height counts.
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
                // `ChatGeneral`: `!BlockList.isBlocked(player, activeChar)` —
                // the *listener's* list decides, one way only.
                if block_list::is_blocked(world, other_oid, sender_oid) {
                    continue;
                }
                let Some(&RegionCell(other_region)) =
                    world.objects.get_component::<RegionCell>(&other_oid)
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
        ChatType::Shout | ChatType::Trade => {
            // Both handlers open with the ban and jail tests. Then each has
            // its own level gate: `ChatShout` reads `MinimumChatLevel` (0 on
            // this dist) with a GM exemption, `ChatTrade` a **hard-coded** 20
            // with none.
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            if chat_type == ChatType::Shout
                && sender_level < world.cfg.general.minimum_chat_level
                && !is_gm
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
            // `GlobalChat` (Shout) / `TradeChat` (Trade) choose the audience.
            // `Region` and a `gm`-scoped channel for a GM both
            // land here; `Global` goes server-wide below; anything else
            // matches no Java branch and the line is dropped in silence.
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
            // `GLOBAL` scope: a non-GM must pass `canUseGlobalChat()`. The
            // gate carries the GM exemption; Java answers with a literal line.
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
            // With `ON` (this dist): everyone whose position maps to the same
            // `MapRegionData.getMapRegionLocId` and who is in the speaker's
            // instance, speaker included. Several regions share one locId and
            // are one audience; a position on no region is locId 0.
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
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
                // The faction split (off on the dist): only the speaker's own
                // side hears it, in both branches.
                if split && !good_evil::same_side(world, sender_oid, other_oid) {
                    continue;
                }
                // The server-wide branch tests the listener's list and
                // nothing else.
                if server_wide {
                    cs.send(say.clone());
                    line.mirror(world, other_oid);
                    continue;
                }
                // **Shout and Trade differ here, and it is not an oversight.**
                // `ChatShout`'s in-region branch tests *both* directions —
                // `!isBlocked(player, activeChar) && !isBlocked(activeChar,
                // player)` — so either party's list suppresses the line.
                // `ChatTrade`'s otherwise-identical branch tests only the
                // listener's. Collapsing them would silently change one.
                if chat_type == ChatType::Shout
                    && block_list::is_blocked(world, sender_oid, other_oid)
                {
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
        ChatType::Whisper => {
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            let target_name = pkt.target.as_deref().unwrap_or_default();
            // `FAKE_PLAYERS_ENABLED && getProperName(target) != null`: a fake
            // player's name is answered by the fake-player branch.
            if crate::game_loop::npc::fake_player::whisper(
                world,
                client_id,
                sender_oid,
                target_name,
                &pkt.text,
            )
            .is_some()
            {
                return;
            }
            // `World.getPlayer(name)` — case-insensitive, so the reply must
            // echo the name as stored, not as the sender typed it. It also
            // finds an offline shop, whose `Player` is still in the world.
            let receiver_oid = super::super::party::find_player_by_name(world, target_name)
                .map(|(_, oid)| oid)
                .or_else(|| {
                    world.offline_traders.keys().copied().find(|oid| {
                        world
                            .objects
                            .get_component::<Player>(oid)
                            .is_some_and(|p| p.name.eq_ignore_ascii_case(target_name))
                    })
                });
            // `receiver != null && !receiver.isSilenceMode(...)`: a receiver in
            // silence mode (the GM toggle) answers exactly like an absent one.
            // `SilenceModeExclude` is `False` on this dist, so the per-sender
            // exclusion list is not kept.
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
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::THAT_PLAYER_IS_NOT_ONLINE,
                );
                return;
            };
            // The receiver tests, in Java's order. Two are literal lines.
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
            // `receiver.getClient() == null || isDetached()` — an offline shop.
            let Some(receiver_cid) = helpers::client_for_player(world, receiver_oid) else {
                helpers::send_message(world, client_id, "Player is in offline mode.");
                return;
            };
            // The faction split (off on the dist): no whispers across sides.
            if faction_split(world) && good_evil::opposed(world, sender_oid, receiver_oid) {
                helpers::send_message(world, client_id, "Player belongs to the opposing faction.");
                return;
            }
            // `MinimumChatLevel` (0 on this dist): a low character may answer
            // someone who whispered to them, but not start a conversation.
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
            // Java `ChatWhisper`: `BlockList.isBlocked(receiver, activeChar)`
            // refuses the PM — the sender gets the refusal notice, nothing is
            // delivered. **Both halves matter**: message-refusal mode *and*
            // the receiver having the sender on their ignore list. Java
            // answers with the same message either way, so a blocked sender
            // cannot tell which it was.
            if block_list::is_blocked(world, receiver_oid, sender_oid) {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
                );
                return;
            }
            // `receiver.getWhisperers().add(activeChar.getObjectId())`.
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
                &sender_name,
                &pkt.text,
                Some((mask, sender_level)),
            );
            helpers::send_to_client(world, receiver_cid, said.clone());
            ChatLine {
                packet: &said,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
            }
            .mirror(world, receiver_oid);
            let echo_name = format!("->{receiver_name}");
            let echo = server_packets::creature_say(
                sender_oid,
                chat_type,
                &echo_name,
                &pkt.text,
                Some((mask, sender_level)),
            );
            helpers::send_to_client(world, client_id, echo.clone());
            ChatLine {
                packet: &echo,
                chat_type,
                name: &echo_name,
                text: &pkt.text,
            }
            .mirror(world, sender_oid);
        }
        ChatType::Party => {
            // ChatParty: not in a party, then the ban and jail tests, then
            // `party.broadcastCreatureSay` (speaker included, blockers
            // skipped).
            if !world.objects.has_component::<PartyRef>(&sender_oid) {
                helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_PARTY);
                return;
            }
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
            };
            super::super::party::party_say(world, sender_oid, &line);
        }
        ChatType::PartyroomCommander | ChatType::PartyroomAll => {
            // ChatPartyRoomCommander / ChatPartyRoomAll: command channel chat.
            // Commander (15) — only the CC leader may speak; All (16) — any
            // party leader in the channel. Silently ignored otherwise (Java).
            // Then the ban and jail tests, and every CC member who has not
            // blocked the speaker receives it.
            let Some(party_id) =
                super::super::party::command_channel::party_id_of(world, sender_oid)
            else {
                return;
            };
            let Some(cc_id) = super::super::party::command_channel::cc_id_of_party(world, party_id)
            else {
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
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
            };
            super::super::party::command_channel::broadcast_creature_say_to_cc(
                world, cc_id, &line, sender_oid,
            );
        }
        ChatType::PartyMatchRoom => {
            // ChatPartyMatchRoom — `CreatureSay` to every member of the room the
            // speaker is in (speaker included), G30. The ban and jail tests
            // run only for a speaker who is in a room.
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            if let Some(room_id) = world.matching_rooms.room_id_of(sender_oid) {
                if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                    return;
                }
                let members = world
                    .matching_rooms
                    .get(room_id)
                    .map(|r| r.all_members())
                    .unwrap_or_default();
                let line = ChatLine {
                    packet: &say,
                    chat_type,
                    name: &sender_name,
                    text: &pkt.text,
                };
                // The faction split (off on the dist): only the speaker's own
                // side in the room hears it.
                let split = faction_split(world);
                for oid in members {
                    if split && !good_evil::same_side(world, sender_oid, oid) {
                        continue;
                    }
                    line.send_to(world, oid);
                }
            }
        }
        ChatType::Clan => {
            // ChatClan: no clan, then the ban and jail tests, then
            // `clan.broadcastCSToOnlineMembers` (speaker included, blockers
            // skipped).
            let clan_id = clan_of_or_zero(world, sender_oid);
            let Some(clan) = world.clans.get(&clan_id).filter(|_| clan_id != 0) else {
                helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_ARE_NOT_IN_A_CLAN);
                return;
            };
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
            };
            for m in &clan.members {
                if block_list::is_blocked(world, m.char_id, sender_oid) {
                    continue;
                }
                line.send_to(world, m.char_id);
            }
        }
        ChatType::Alliance => {
            // ChatAlliance: no clan or a clan outside any alliance, then the
            // ban and jail tests, then `clan.broadcastToOnlineAllyMembers` —
            // every online member of every clan of the alliance, speaker
            // included. Unlike clan chat, Java applies no block-list filter
            // here.
            let clan_id = clan_of_or_zero(world, sender_oid);
            let ally_id = world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
            if clan_id == 0 || ally_id == 0 {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::YOU_ARE_NOT_IN_AN_ALLIANCE,
                );
                return;
            }
            if handler_refuses(world, client_id, sender_oid, chat_type, true) {
                return;
            }
            let say =
                server_packets::creature_say(sender_oid, chat_type, &sender_name, &pkt.text, None);
            let line = ChatLine {
                packet: &say,
                chat_type,
                name: &sender_name,
                text: &pkt.text,
            };
            for ally_clan in super::super::clans::ally_clan_ids(world, ally_id) {
                let Some(clan) = world.clans.get(&ally_clan) else {
                    continue;
                };
                for m in &clan.members {
                    line.send_to(world, m.char_id);
                }
            }
        }
        ChatType::World => world_chat(world, client_id, sender_oid, &sender_name, &pkt.text),
        ChatType::HeroVoice => hero_voice(world, client_id, sender_oid, &sender_name, &pkt.text),
        ChatType::PetitionPlayer | ChatType::PetitionGm => {
            // ChatPetition: the ban and jail tests, then a speaker outside a
            // consultation is told so; otherwise the line goes to both
            // participants (`sendActivePetitionMessage`, G31).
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
            super::super::moderation::petition::send_active_petition_message(
                world, sender_oid, &pkt.text,
            );
        }
        // Server-sent only (ferry announcements / event announcements); a
        // client never legitimately originates these, so drop them.
        ChatType::Boat
        | ChatType::Announcement
        | ChatType::CriticalAnnounce
        | ChatType::Battlefield
        | ChatType::NpcGeneral
        | ChatType::NpcShout => {}
    }
}

/// SM 966, the notice a chat-banned speaker gets on a `BanChatChannels`
/// channel — from `Say2` and from every channel handler. Java sends it without
/// filling its `$s1`.
const CHAT_BAN_NOTICE: i16 = sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED_IF_YOU_TRY_TO_CHAT_BEFORE_THE_PROHIBITION_IS_REMOVED_THE_PROHIBITION_TIME_WILL_INCREASE_EVEN_FURTHER_CHATTING_BAN_TIME_REMAINING_S1_SEC;

/// The two tests the channel handlers open with, answered for the speaker:
///
/// * `isChatBanned() && BAN_CHAT_CHANNELS.contains(type)` → SM 966. `Say2`
///   has already stopped a banned speaker's ordinary line, so this is what
///   stops a line that starts with "." and is not a voiced command.
/// * with `check_jail`: `JAIL_DISABLE_CHAT && isJailed() && !isGM()` → SM 147.
///   `ChatGeneral` has no such test, so it passes `false`.
///
/// Returns true when the line was refused.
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
