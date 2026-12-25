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

use crate::enums::ChatType;
use crate::game_loop::character::{good_evil, inventory};
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::AdminFlags;
use crate::model::components::social::{PartyRef, Whisperers};
use crate::model::components::space::{Position, RegionCell};
use crate::model::inventory::{Inventory, ItemInstance};
use crate::model::region::regions_adjacent;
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
                crate::config::general::ChatScope::Region => true,
                crate::config::general::ChatScope::GmOnly => is_gm,
                _ => false,
            };
            let server_wide = !region_scoped && scope == crate::config::general::ChatScope::Global;
            if !region_scoped && !server_wide {
                return;
            }
            // `GLOBAL` scope: a non-GM must pass `canUseGlobalChat()`. The
            // gate carries the GM exemption; Java answers with a literal line.
            if server_wide
                && !super::super::client::flood::gate(
                    world,
                    client_id,
                    crate::config::flood_protector::FloodAction::GlobalChat,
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

/// `ChatGeneral`'s voiced-command lookup, run on the line as `Say2` hands it
/// over — after the item links are published and the say filter has run.
/// Returns whether a command ran.
///
/// A `.`-prefixed line is a voiced command, not chat — the handler runs and
/// the text is never broadcast. Java's `MasterHandler` registers each handler
/// only when its `Custom/*.ini` flag is on, so an
/// unregistered command falls through to being *said*; the gates in
/// [`run_voiced`] keep that shape.
///
/// The split is `ChatGeneral`'s: with more than one `StringTokenizer` token
/// the command is the first token without its dot and the params are
/// everything after `command` and one delimiter; with one token the command is
/// the whole line after the dot (so `.online ` with a trailing space names no
/// command and is said aloud) and there are no params.
///
/// `.changepassword` (`voiced/ChangePassword`) needs `AllowChangePassword`,
/// which is `False` on this dist, so Java never registers it and the line is
/// said aloud — here too; with it on, the request goes to the login server,
/// which holds the credentials.
///
/// The `voice .<command> [params]` html bypass (`bypass/npc/VoiceCommand`)
/// splits on its own and calls [`run_voiced`] directly.
pub(crate) fn voiced_command(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    text: &str,
) -> bool {
    let Some(rest) = text.strip_prefix('.') else {
        return false;
    };
    // `StringTokenizer`'s default delimiters.
    let is_delim = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let tokens = text.split(is_delim).filter(|t| !t.is_empty()).count();
    let (command, params) = if tokens > 1 {
        // The first token starts at byte 0 (the dot), so it ends at the first
        // delimiter; `text.substring(command.length() + 2)` is everything past
        // that one delimiter.
        let end = rest.find(is_delim).unwrap_or(rest.len());
        let command = &rest[..end];
        let after = &rest[end..];
        let skip = after.chars().next().map_or(0, char::len_utf8);
        (command, Some(&after[skip..]))
    } else {
        (rest, None)
    };
    run_voiced(world, client_id, sender_oid, command, params)
}

/// `VoicedCommandHandler.getHandler(command)` + `onCommand(command, player,
/// params)`: the registration gates of `MasterHandler` and the handlers.
/// Returns whether a handler is registered for `command` (Java's `vcdUsed`;
/// the handler's own return value is ignored there).
pub(crate) fn run_voiced(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    command: &str,
    params: Option<&str>,
) -> bool {
    match command {
        // `voiced/ExperienceGain`, registered unconditionally.
        "expoff" | "expon" => {
            let off = command == "expoff";
            let was_off =
                crate::game_loop::helpers::player_var(world, sender_oid, "EXPOFF") == Some("true");
            if off != was_off {
                crate::game_loop::helpers::set_player_var(
                    world,
                    sender_oid,
                    "EXPOFF",
                    if off { "true" } else { "false" },
                );
                crate::game_loop::helpers::send_message(
                    world,
                    client_id,
                    if off {
                        "Experience gain is disabled."
                    } else {
                        "Experience gain is enabled."
                    },
                );
            }
            true
        }
        // `voiced/Offline`: registered with `EnableOfflineCommand` and either
        // offline mode on.
        "offline"
            if world.cfg.offline_trade.enable_offline_command
                && world.cfg.offline_trade.any_enabled() =>
        {
            super::super::commerce::offline_trade::handle_voiced_offline(world, client_id);
            true
        }
        // `handlers/voicedcommandhandlers/Premium` — the account panel.
        // Gated on the same `EnablePremiumSystem` Java gates it on, so with
        // the system off the line falls through and is said aloud.
        "premium" if world.cfg.premium.enabled => {
            super::super::admin::premium::show_premium_panel(world, client_id, sender_oid);
            true
        }
        "online" if world.cfg.custom_misc.online_command => {
            handle_voiced_online(world, client_id);
            true
        }
        "bank" | "deposit" | "withdraw" if world.cfg.banking.enabled => {
            handle_voiced_banking(world, client_id, sender_oid, command);
            true
        }
        "play" | "playskills" | "playitems" | "playpotion" if world.cfg.auto_play.enabled => {
            super::super::automation::play::handle_voiced(
                world, client_id, sender_oid, command, params,
            );
            true
        }
        "apon" | "apoff" | "potionon" | "potionoff" if world.cfg.auto_potions.enabled => {
            super::super::automation::potions::handle_voiced(world, client_id, sender_oid, command);
            true
        }
        "sellbuff" | "sellbuffs" if world.cfg.sell_buffs.enabled => {
            super::super::commerce::sell_buffs::send_sell_menu(world, client_id, sender_oid);
            true
        }
        // `voiced/ChangePassword`, registered with `AllowChangePassword`.
        "changepassword" if world.cfg.custom_misc.allow_change_password => {
            handle_voiced_change_password(world, client_id, sender_oid, params);
            true
        }
        // `handlers/voicedcommandhandlers/ChatAdmin`.
        "banchat" | "chatban" | "unbanchat" | "chatunban" if world.cfg.custom_npc.chat_admin => {
            super::super::admin::moderation::voiced_chat_admin(
                world, client_id, sender_oid, command, params,
            );
            true
        }
        _ => false,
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
/// Its `isChatBanned() && BAN_CHAT_CHANNELS.contains(type)` branch sits between
/// the level and jail tests. `Say2` stops a banned speaker's ordinary line
/// first, so the branch is reached only by a line that starts with ".".
///
/// The `FACTION_SYSTEM_ENABLED && FACTION_SPECIFIC_CHAT` split (the speaker's
/// side only) is off on this dist (`EnableFactionSystem = False`), so every
/// online player hears the line.
fn world_chat(world: &mut World, client_id: u32, sender_oid: i32, sender_name: &str, text: &str) {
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
    crate::game_loop::quests::notify_world_chat(world, sender_oid);
}

/// Port of `handlers/chathandlers/ChatHeroVoice` — the hero channel (`%`):
/// server-wide, heroes only, one line per ten seconds.
///
/// The ban and jail tests follow the hero test. `Say2` has already stopped a
/// banned speaker's ordinary line and every jailed speaker on this channel,
/// so only the ban test can still fire, for a line that starts with ".". With
/// the faction split on (off on this dist) only the speaker's side hears it.
fn hero_voice(world: &mut World, client_id: u32, sender_oid: i32, sender_name: &str, text: &str) {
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
fn faction_split(world: &World) -> bool {
    good_evil::enabled(world) && world.cfg.custom_misc.faction_specific_chat
}

/// The `CreatureSay` whisper-tail relation mask (receiver's view of the
/// sender), as Java's player constructor builds it: 0x01 friend, 0x02 same
/// clan, 0x04 mentor or mentee of each other, 0x08 same alliance, and 0x10
/// for a GM sender, whose level is then left out.
fn whisper_relation_mask(world: &World, sender_oid: i32, receiver_oid: i32) -> u8 {
    let player = |oid| world.objects.get_component::<crate::model::Player>(&oid);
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

/// `SnoopQuit` (0xB4) — the GM closed a snoop window, so both halves of the
/// link come apart (`target.removeSnooper(player)` +
/// `player.removeSnooped(target)`).
///
/// Java takes the *snooped* player's object id off the wire and looks them up
/// in the world; a target who has since logged out is not found, and its
/// logout already took both halves apart ([`on_player_leave_world`]).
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

/// One player chat line on its way to its listeners: the `CreatureSay` bytes
/// plus what `Snoop` repeats of it.
///
/// Java mirrors a line from the *receiving* end: `CreatureSay.runImpl(player)`
/// runs for every player the packet reaches and calls
/// `player.broadcastSnoop(type, senderName, text, this)`, so a GM snooping
/// someone (`//snoop`) sees what that player **hears** — their own lines
/// through the echo every channel sends its speaker, everyone else's as they
/// arrive — and gets each as the `CreatureSay` itself and as a `Snoop` naming
/// the snooped player.
pub(crate) struct ChatLine<'a> {
    pub packet: &'a [u8],
    pub chat_type: ChatType,
    /// The `CreatureSay`'s sender-name slot as the receiver sees it — the
    /// shown name, or `->name` on a whisper's echo.
    pub name: &'a str,
    pub text: &'a str,
}

impl ChatLine<'_> {
    /// Deliver the line to `receiver`, mirrored to whoever snoops them.
    pub(crate) fn send_to(&self, world: &World, receiver: i32) {
        helpers::send_to_player(world, receiver, self.packet.to_vec());
        self.mirror(world, receiver);
    }

    /// `receiver.broadcastSnoop(...)`, for a line already sent to `receiver`.
    /// A receiver with no client (an offline shop) runs no `runImpl`.
    pub(crate) fn mirror(&self, world: &World, receiver: i32) {
        if !is_snooped(world, receiver) {
            return;
        }
        mirror_parts(
            world,
            receiver,
            self.packet,
            self.chat_type,
            self.name,
            self.text,
        );
    }
}

/// A connected player some GM snoops: only such a receiver's `runImpl` has
/// anything to mirror. A receiver with no client (an offline shop) runs none.
fn is_snooped(world: &World, receiver: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&receiver)
        .is_some_and(|p| !p.snoop_listeners.is_empty())
        && helpers::client_for_player(world, receiver).is_some()
}

/// `broadcastSnoop`'s body: the `CreatureSay` itself and a `Snoop` naming the
/// snooped player, to each GM listening.
fn mirror_parts(
    world: &World,
    receiver: i32,
    packet: &[u8],
    chat_type: ChatType,
    name: &str,
    text: &str,
) {
    let Some(p) = world.objects.get_component::<Player>(&receiver) else {
        return;
    };
    let snoop = server_packets::snoop(receiver, &p.name, chat_type, name, text);
    for &gm in &p.snoop_listeners {
        helpers::send_to_player(world, gm, packet.to_vec());
        helpers::send_to_player(world, gm, snoop.clone());
    }
}

/// `CreatureSay.runImpl(receiver)` for a line built outside [`ChatLine`] — an
/// announcement, a GM-channel notice, a server line: the `Snoop` fields are
/// read back out of the `SAY2` bytes. Java's `Snoop` writes a null sender
/// name or text as an empty string (the system-message and NpcString forms).
pub(crate) fn mirror_say(world: &World, receiver: i32, packet: &[u8]) {
    if !is_snooped(world, receiver) {
        return;
    }
    let Some((chat_type, name, text)) = parse_say(packet) else {
        return;
    };
    mirror_parts(world, receiver, packet, chat_type, &name, &text);
}

/// [`mirror_say`] for a line sent to every player online.
pub(crate) fn mirror_say_to_all_online(world: &World, packet: &[u8]) {
    for receiver in world.in_game_player_oids() {
        mirror_say(world, receiver, packet);
    }
}

/// The channel, sender-name slot and text of a `SAY2` packet
/// (`server_packets::creature_say` / `creature_say_system`).
fn parse_say(packet: &[u8]) -> Option<(ChatType, String, String)> {
    if packet.first() != Some(&crate::network::server_packets::opcodes::SAY2) {
        return None;
    }
    let body = packet.get(1..)?;
    let mut r = commons::network::PacketReader::new(body);
    let _sender = r.read_i32()?;
    let chat_type = ChatType::from_client_id(r.read_i32()?)?;
    // The system-message form: an int `charId` in the name slot and a message
    // id, nothing after — both null in Java's `Snoop`.
    let rest = body.get(8..)?;
    if rest.len() == 8 && rest[4..8] != (-1i32).to_le_bytes() {
        return Some((chat_type, String::new(), String::new()));
    }
    let name = r.read_string()?;
    let message_id = r.read_i32()?;
    let text = if message_id == -1 {
        r.read_string()?
    } else {
        String::new()
    };
    Some((chat_type, name, text))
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
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, sender_oid)
            {
                crate::game_loop::client::dispatch::report_refused(
                    world,
                    client_id,
                    "item-link",
                    &format!(
                        "object {sender_oid} tried to publish item {object_id} it does not own"
                    ),
                );
            }
            return false;
        }
        publish.push(object_id);

        // Java `pos1 = _text.indexOf(8, pos) + 1` with `pos1 == 0` — i.e. no
        // closing marker — logged as an invalid publish message and dropped.
        let Some(close) = find_char(&chars, ITEM_LINK_MARKER, pos) else {
            if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, sender_oid)
            {
                crate::game_loop::client::dispatch::report_refused(
                    world,
                    client_id,
                    "item-link",
                    &format!("object {sender_oid} sent an item link with no closing marker"),
                );
            }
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
    let Some((item, equipped, owner)) = find_published_item(world, object_id) else {
        return;
    };
    let Some(template) = world.data.item_data.get(item.item_id) else {
        return;
    };
    let rows = crate::game_loop::items::conditions::owner_rows(world, owner, [&item]);
    helpers::send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_rp_item_link(&item, template, equipped, &rows),
    );
}

/// Java `World.findObject(objectId)` narrowed to items: the published item is
/// looked up live, so the reader sees its *current* state (enchant, count) and
/// the link keeps working after a trade. Only inventories of loaded players
/// are searched — an item whose owner logged off is gone from the world in
/// Java too, and its `_published` flag died with the `Item` instance.
fn find_published_item(world: &World, object_id: i32) -> Option<(ItemInstance, bool, i32)> {
    let owners = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied());
    for owner in owners {
        let Some(inv) = world.objects.get_component::<Inventory>(&owner) else {
            continue;
        };
        if let Some(item) = inv.by_object_id(object_id) {
            let equipped = inv.paperdoll_slot_of(object_id).is_some();
            return Some((*item, equipped, owner));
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
    // `Player.deleteMe`: `removeSnooper(this)` on everyone this GM snoops and
    // `removeSnooped(this)` on every GM snooping this player, so a GM who
    // comes back is not still listening, and nobody keeps listening to a
    // character who left.
    let (snooped, listeners) = world
        .objects
        .get_component::<Player>(&player_object_id)
        .map(|p| (p.snooped.clone(), p.snoop_listeners.clone()))
        .unwrap_or_default();
    for target in snooped {
        if let Some(t) = world.objects.get_component_mut::<Player>(&target) {
            t.snoop_listeners.retain(|&oid| oid != player_object_id);
        }
    }
    for gm in listeners {
        if let Some(g) = world.objects.get_component_mut::<Player>(&gm) {
            g.snooped.retain(|&oid| oid != player_object_id);
        }
    }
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
/// `voiced/ChangePassword.onCommand`: no params opens
/// `mods/ChangePassword.htm`; otherwise the first three `StringTokenizer`
/// tokens are the current, new and repeated password, checked here and sent
/// to the login server (`sendChangePassword`), whose
/// `ChangePasswordResponse` carries the outcome line back.
fn handle_voiced_change_password(
    world: &mut World,
    client_id: u32,
    sender_oid: i32,
    params: Option<&str>,
) {
    let Some(params) = params else {
        let html = crate::data::htm_cache::read_htm(format!(
            "{}data/html/mods/ChangePassword.htm",
            world.data.root
        ))
        .unwrap_or_else(|| {
            "<html><body><br><br><center><font color=LEVEL>404:</font> File Not Found</center></body></html>"
                .to_string()
        });
        helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
        return;
    };
    let is_delim = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}');
    let mut tokens = params.split(is_delim).filter(|t| !t.is_empty());
    let (Some(current), Some(new), Some(repeat)) = (tokens.next(), tokens.next(), tokens.next())
    else {
        helpers::send_message(
            world,
            client_id,
            "Invalid password data! You have to fill all boxes.",
        );
        return;
    };
    // `String.length()`: UTF-16 units.
    let len = new.encode_utf16().count();
    let refusal = if new != repeat {
        Some("The new password doesn't match with the repeated one!")
    } else if len < 3 {
        Some("The new password is shorter than 3 chars! Please try with a longer one.")
    } else if len > 30 {
        Some("The new password is longer than 30 chars! Please try with a shorter one.")
    } else {
        None
    };
    if let Some(line) = refusal {
        helpers::send_message(world, client_id, line);
        return;
    }
    let account = match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => s.account().to_string(),
        _ => return,
    };
    let character = world
        .objects
        .get_component::<crate::model::Player>(&sender_oid)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    let _ = world
        .login
        .link
        .send(crate::loginlink::LoginLinkCommand::ChangePassword {
            account,
            character,
            old_password: current.to_string(),
            new_password: new.to_string(),
        });
}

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
/// is memory-first and the inventory flushes on the next autosave. The take is
/// `reduceAdena`/`destroyItemByItemId` with `sendMessage = false`: an
/// `InventoryUpdate` and no "disappeared" line.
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
            if !inventory::take_items(world, client_id, player_oid, ADENA_ITEM_ID, adena) {
                return;
            }
            bank_add(world, player_oid, GOLDBAR_ITEM_ID, goldbars);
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
            if !inventory::take_items(world, client_id, player_oid, GOLDBAR_ITEM_ID, goldbars) {
                return;
            }
            bank_add(world, player_oid, ADENA_ITEM_ID, adena);
            let text =
                format!("Thank you, you now have {adena} Adena, and {goldbars} less Goldbar(s).");
            helpers::send_message(world, client_id, &text);
        }
        _ => {}
    }
}

/// The banking add. J, fixed: Java adds through `getInventory().addItem`,
/// which sends no `InventoryUpdate`, so the client does not show the new
/// goldbars (or adena) until something else refreshes the bag; here the add
/// carries its update.
fn bank_add(world: &mut World, player_oid: i32, item_id: i32, count: i64) {
    if let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    {
        inventory::send_inventory_update(world, player_oid, changes);
    }
}

fn get_used_world_chat(world: &World, player_oid: i32) -> i32 {
    helpers::player_var_int(
        world,
        player_oid,
        crate::model::components::player::WORLD_CHAT_USED,
        0,
    )
}
