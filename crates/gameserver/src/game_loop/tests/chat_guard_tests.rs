//! `Say2`'s own pre-dispatch guards — the ones that run before any
//! `handlers/chathandlers/*` handler sees the line.

use super::clans_tests::install_clan;
use super::visibility_tests::players_at;
use super::*;
use crate::game_loop::social::chat;
use data::enums::ChatType;
use data::model::Player;
use network::server_packets::{opcodes, sm_ids};

fn line(ty: ChatType, text: &str) -> Vec<u8> {
    // Whisper carries a target name; every other channel does not.
    let target = (ty == ChatType::Whisper).then_some("P2002");
    say2_body(text, ty.client_id(), target)
}

/// Two players in earshot of each other, both high enough for world chat.
fn two_players(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let speaker = ingame_player(world, 1, 2001, 0, 0, 0);
    let listener = ingame_player(world, 2, 2002, 0, 0, 0);
    for oid in [2001, 2002] {
        world.player_mut(oid).level = 40;
        world
            .objects
            .add_components(&oid, model::components::player::PlayerVariables::default());
    }
    (speaker, listener)
}

/// The system messages the speaker is answered with on saying `text` in `ty`.
/// The listener hears nothing.
#[track_caller]
fn refused(
    world: &mut World,
    [speaker, listener]: [&mut UnboundedReceiver<bytes::Bytes>; 2],
    ty: ChatType,
    text: &str,
) -> Vec<i16> {
    drain(speaker);
    drain(listener);
    chat::handle_say2(world, 1, &line(ty, text));
    let heard = drain(listener);
    assert!(heard.is_empty(), "{ty:?} {text:?} must not reach anyone");
    sm_ids_of(&drain(speaker))
}

/// Whether the listener hears the speaker say "hi" in `ty`.
fn heard(world: &mut World, listener: &mut UnboundedReceiver<bytes::Bytes>, ty: ChatType) -> bool {
    drain(listener);
    chat::handle_say2(world, 1, &line(ty, "hi"));
    has_opcode(&drain(listener), opcodes::SAY2)
}

/// `Say2`'s jail gate — the sibling of the one `world_chat` applies, and
/// deliberately **not** a copy of it. Java silences a prisoner on exactly four
/// channels (whisper, shout, trade, hero voice), leaves ordinary/party/clan
/// chat open, and answers with a literal `sendMessage` line rather than a
/// `SystemMessage`.
///
/// The channel *set* is the whole point. Asserting only that a jailed player is
/// refused somewhere would pass just as well if the gate covered every channel,
/// which is the plausible way to get this wrong — so the open channel is
/// asserted too.
///
/// `JailDisableChat` ships `True`; with it off a prisoner chats freely.
#[test]
fn jail_silences_four_channels_and_leaves_the_rest_open() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    world.player_mut(2001).jailed = true;

    for ty in [
        ChatType::Whisper,
        ChatType::Shout,
        ChatType::Trade,
        ChatType::HeroVoice,
    ] {
        // Java answers with `sendMessage(String)`, which is SM `S1_2` — not
        // one of the prohibition SystemMessages the chat-ban path sends.
        assert_eq!(
            refused(&mut world, [&mut rx, &mut listener_rx], ty, "hello"),
            vec![sm_ids::S1_2],
            "{ty:?} refused with Java's literal jail line"
        );
    }

    // GENERAL is absent from Java's list: a prisoner may still talk locally.
    assert!(
        heard(&mut world, &mut listener_rx, ChatType::General),
        "ordinary chat stays open in jail"
    );

    world.cfg.general.jail_disable_chat = false;
    for ty in [ChatType::Whisper, ChatType::Shout, ChatType::Trade] {
        assert!(
            heard(&mut world, &mut listener_rx, ty),
            "JailDisableChat = False opens {ty:?}"
        );
    }
    // The speaker is no hero, so the handler refuses; the jail gate does not.
    drain(&mut rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::HeroVoice, "hi"));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::ONLY_HEROES_CAN_ENTER_THE_HERO_CHANNEL]
    );
}

/// `Say2`'s olympiad gate: no chat on **any** channel while in a bout or merely
/// registered, and no GM exemption. Contrast the jail gate above, which is
/// per-channel — porting one as a copy of the other would be wrong twice.
#[test]
fn the_olympiad_gate_silences_every_channel() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);

    // Registration alone is enough — Java checks `isInOlympiadMode() ||
    // isRegistered()`, so no match need be running.
    world.olympiad.non_class_registers.insert(2001);

    for ty in [ChatType::General, ChatType::Shout, ChatType::World] {
        assert_eq!(
            refused(&mut world, [&mut rx, &mut listener_rx], ty, "hi"),
            vec![sm_ids::YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD],
            "{ty:?} refused with the olympiad line"
        );
    }

    world.olympiad.non_class_registers.remove(&2001);
    assert!(
        heard(&mut world, &mut listener_rx, ChatType::General),
        "chat returns once the registration is gone"
    );
}

/// The dist's `BanChatChannels`; the fixture default is an empty list.
fn dist_ban_channels(world: &mut World) {
    world.cfg.chat_filter = data::config::chat_filter::ChatFilterConfig::from_parts(
        &commons::config::PropertiesParser::from_content(
            "General.ini",
            "BanChatChannels = GENERAL;SHOUT;WORLD;TRADE;HERO_VOICE;WHISPER\n",
        ),
        "",
    );
}

fn chat_ban(world: &mut World, oid: i32) {
    use data::model::punishment::{PunishmentAffect, PunishmentType};
    crate::game_loop::moderation::punishment::start_punishment(
        world,
        oid.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        0,
        String::new(),
        "test".to_string(),
    );
}

const CHAT_BAN_NOTICE: i16 = sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED_IF_YOU_TRY_TO_CHAT_BEFORE_THE_PROHIBITION_IS_REMOVED_THE_PROHIBITION_TIME_WILL_INCREASE_EVEN_FURTHER_CHATTING_BAN_TIME_REMAINING_S1_SEC;

/// A chat-banned speaker is told with SM 966, and a line that starts with "."
/// does not get past the ban: `Say2` lets it through, each channel handler
/// repeats the test.
#[test]
fn a_chat_ban_holds_against_a_dot_line_and_answers_966() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    dist_ban_channels(&mut world);
    chat_ban(&mut world, 2001);
    assert_eq!(CHAT_BAN_NOTICE, 966);

    for ty in [
        ChatType::General,
        ChatType::Shout,
        ChatType::Trade,
        ChatType::Whisper,
        ChatType::World,
    ] {
        for text in ["hello", ".hello"] {
            assert_eq!(
                refused(&mut world, [&mut rx, &mut listener_rx], ty, text),
                vec![CHAT_BAN_NOTICE],
                "{ty:?} {text:?} refused with the prohibition notice"
            );
        }
    }
}

/// The handlers' own jail test: party and clan chat are closed to a prisoner
/// with SM 147, and a GM is exempt.
#[test]
fn jail_closes_party_and_clan_chat_except_for_a_gm() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    make_party(&mut world, &[2001, 2002], LootRule::FindersKeepers);
    install_clan(&mut world, 900, &[2001, 2002]);
    world.player_mut(2001).jailed = true;

    for ty in [ChatType::Party, ChatType::Clan] {
        assert_eq!(
            refused(&mut world, [&mut rx, &mut listener_rx], ty, "hi"),
            vec![sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED],
            "{ty:?} refused with SM 147"
        );
    }

    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.player_mut(2001).access_level = world.data.admin.highest_level();
    assert!(
        heard(&mut world, &mut listener_rx, ChatType::Party),
        "a jailed GM still has party chat"
    );
}

/// `ChatGeneral` goes through `forEachVisibleObjectInRange`: same instance,
/// and a 3D distance of at most 1250.
#[test]
fn general_chat_counts_height_and_stays_in_its_instance() {
    let (mut world, ..) = test_world();
    // 1000 across and 1000 up: 1414 away in 3D, though 1000 in 2D.
    let too_high = (1000, 0, 1000);
    let spots = [(0, 0, 0), (1000, 0, 0), too_high, (1000, 0, 0)];
    let [_speaker, mut near, mut above, mut instanced] = players_at(&mut world, 2001, spots);
    world
        .objects
        .add_components(&2004, model::components::space::InstanceId(5));

    chat::handle_say2(&mut world, 1, &line(ChatType::General, "hi"));
    assert!(drain(&mut near).iter().any(|p| p[0] == opcodes::SAY2));
    assert!(drain(&mut above).is_empty(), "too far once height counts");
    assert!(drain(&mut instanced).is_empty(), "another instance");
}

/// Shout and Trade compare `getMapRegionLocId`, which several regions share,
/// and require the speaker's instance.
#[test]
fn shout_and_trade_reach_every_region_of_the_same_loc_id() {
    use data::map_region::{MapRegion, MapRegionData};
    let (mut world, ..) = test_world();
    let region = |name: &str, loc_id: i32, tile: (i32, i32)| MapRegion {
        name: name.into(),
        loc_id,
        bbs: 0,
        respawn_points: Vec::new(),
        tiles: vec![tile],
    };
    // World x 0, 40000 and 80000 fall on map tiles 20, 21 and 22 (y 0 = 18).
    world.data.map_region = MapRegionData::from_regions(vec![
        region("first", 910, (20, 18)),
        region("second", 910, (21, 18)),
        region("third", 911, (22, 18)),
    ])
    .into();
    let spots = [(0, 0, 0), (40_000, 0, 0), (80_000, 0, 0), (40_000, 100, 0)];
    let [_speaker, mut same_loc, mut other_loc, mut instanced] =
        players_at(&mut world, 2001, spots);
    world
        .objects
        .add_components(&2004, model::components::space::InstanceId(5));
    world.player_mut(2001).level = 40;

    for ty in [ChatType::Shout, ChatType::Trade] {
        for rx in [&mut same_loc, &mut other_loc, &mut instanced] {
            drain(rx);
        }
        chat::handle_say2(&mut world, 1, &line(ty, "hi"));
        assert!(
            drain(&mut same_loc).iter().any(|p| p[0] == opcodes::SAY2),
            "{ty:?}: another region with the same locId hears it"
        );
        assert!(drain(&mut other_loc).is_empty(), "{ty:?}: another locId");
        assert!(drain(&mut instanced).is_empty(), "{ty:?}: another instance");
    }
}

/// The one system message among `pkts` is the literal line `text`.
#[track_caller]
fn assert_only_told(pkts: &[Vec<u8>], text: &str) {
    assert_eq!(sm_ids_of(pkts), [sm_ids::S1_2], "{text}");
    assert!(pkts.iter().any(|p| contains_utf16(p, text)), "{text}");
}

/// `ChatWhisper`'s receiver tests, in Java's order: jailed, chat-banned,
/// offline shop.
#[test]
fn a_whisper_checks_the_receiver_before_it_is_delivered() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    let whisper = line(ChatType::Whisper, "psst");

    // Jailed receiver: a literal line.
    world
        .objects
        .get_component_mut::<Player>(&2002)
        .unwrap()
        .jailed = true;
    drain(&mut rx);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &whisper);
    assert_only_told(&drain(&mut rx), "Player is in jail.");
    commons::assert_empty!(drain(&mut listener_rx));
    world.player_mut(2002).jailed = false;

    // Chat-banned receiver: the message-refusal notice, on any channel list.
    chat_ban(&mut world, 2002);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &whisper);
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE]
    );
    commons::assert_empty!(drain(&mut listener_rx));
    assert!(crate::game_loop::moderation::punishment::stop_punishment(
        &mut world,
        "2002",
        data::model::punishment::PunishmentAffect::Character,
        data::model::punishment::PunishmentType::ChatBan
    ));

    // An offline shop: the `Player` is in the world, its client is gone.
    world.clients.remove(&2);
    world.offline_traders.insert(
        2002,
        crate::game_loop::commerce::offline_trade::OfflineTrader {
            start_time_millis: 0,
        },
    );
    chat::handle_say2(&mut world, 1, &whisper);
    assert_only_told(&drain(&mut rx), "Player is in offline mode.");
}

/// `MinimumChatLevel` on whispers: a low character cannot start a
/// conversation but may answer someone who whispered to them.
#[test]
fn a_low_level_character_may_answer_a_whisper_but_not_start_one() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    world.cfg.general.minimum_chat_level = 30;
    world.player_mut(2001).level = 10;

    let rxs = [&mut rx, &mut listener_rx];
    assert_eq!(
        refused(&mut world, rxs, ChatType::Whisper, "hi"),
        vec![sm_ids::NON_PREMIUM_USERS_LV_S1_OR_LOWER_CAN_RESPOND_TO_A_WHISPER_BUT_CANNOT_INITIATE_IT]
    );

    // 2002 whispers first; 2001 is now free to answer.
    chat::handle_say2(
        &mut world,
        2,
        &say2_body("you there?", ChatType::Whisper.client_id(), Some("P2001")),
    );
    assert!(
        heard(&mut world, &mut listener_rx, ChatType::Whisper),
        "the answer is delivered"
    );
}

/// `ChatPetition` outside a consultation answers SM 745 instead of dropping
/// the line in silence.
#[test]
fn petition_chat_outside_a_consultation_is_answered() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    let rxs = [&mut rx, &mut listener_rx];
    assert_eq!(
        refused(&mut world, rxs, ChatType::PetitionPlayer, "help"),
        vec![sm_ids::YOU_ARE_CURRENTLY_NOT_IN_A_PETITION_CHAT]
    );
}
