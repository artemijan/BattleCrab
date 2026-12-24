//! `Say2`'s own pre-dispatch guards — the ones that run before any
//! `handlers/chathandlers/*` handler sees the line.

use super::*;
use crate::enums::ChatType;
use crate::game_loop::social::chat;
use crate::model::Player;
use crate::network::server_packets::{opcodes, sm_ids};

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
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .expect("player")
            .level = 40;
        world
            .objects
            .add_components(&oid, model::components::player::PlayerVariables::default());
    }
    (speaker, listener)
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
#[test]
fn jail_silences_four_channels_and_leaves_the_rest_open() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .jailed = true;

    for ty in [
        ChatType::Whisper,
        ChatType::Shout,
        ChatType::Trade,
        ChatType::HeroVoice,
    ] {
        drain(&mut rx);
        drain(&mut listener_rx);
        chat::handle_say2(&mut world, 1, &line(ty, "hello"));
        assert!(
            drain(&mut listener_rx).is_empty(),
            "{ty:?} must not reach anyone from jail"
        );
        // Java answers with `sendMessage(String)`, which is SM `S1_2` — not
        // one of the prohibition SystemMessages the chat-ban path sends.
        assert_eq!(
            ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::S1_2],
            "{ty:?} refused with Java's literal jail line"
        );
    }

    // GENERAL is absent from Java's list: a prisoner may still talk locally.
    drain(&mut rx);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::General, "hi"));
    assert!(
        drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "ordinary chat stays open in jail"
    );
}

/// The jail gate is gated on `JailDisableChat`, which ships `True` — with it
/// off a prisoner chats freely on all four channels.
#[test]
fn the_jail_gate_honours_its_config_flag() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .jailed = true;
    world.cfg.general.jail_disable_chat = false;

    drain(&mut rx);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::Shout, "hi"));
    assert!(
        drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "JailDisableChat = False lets a prisoner shout"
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
        drain(&mut rx);
        drain(&mut listener_rx);
        chat::handle_say2(&mut world, 1, &line(ty, "hi"));
        assert!(
            drain(&mut listener_rx).is_empty(),
            "{ty:?} must not reach anyone while registered"
        );
        assert_eq!(
            ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::YOU_CANNOT_CHAT_WHILE_PARTICIPATING_IN_THE_OLYMPIAD],
            "{ty:?} refused with the olympiad line"
        );
    }

    world.olympiad.non_class_registers.remove(&2001);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::General, "hi"));
    assert!(
        drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "chat returns once the registration is gone"
    );
}

/// The dist's `BanChatChannels`; the fixture default is an empty list.
fn dist_ban_channels(world: &mut World) {
    world.cfg.chat_filter = crate::config::chat_filter::ChatFilterConfig::from_parts(
        &commons::config::PropertiesParser::from_content(
            "General.ini",
            "BanChatChannels = GENERAL;SHOUT;WORLD;TRADE;HERO_VOICE;WHISPER\n",
        ),
        "",
    );
}

fn chat_ban(world: &mut World, oid: i32) {
    use crate::model::punishment::{PunishmentAffect, PunishmentType};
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
            drain(&mut rx);
            drain(&mut listener_rx);
            chat::handle_say2(&mut world, 1, &line(ty, text));
            assert!(
                drain(&mut listener_rx).is_empty(),
                "{ty:?} {text:?} must not reach anyone"
            );
            assert_eq!(
                ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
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
    let mut clan = test_clan(900, 2001);
    clan.members = vec![clan_member_p(2001), clan_member_p(2002)];
    world.clans.insert(900, clan);
    for oid in [2001, 2002] {
        world
            .objects
            .get_component_mut::<Player>(&oid)
            .unwrap()
            .clan_id = 900;
    }
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .jailed = true;

    for ty in [ChatType::Party, ChatType::Clan] {
        drain(&mut rx);
        drain(&mut listener_rx);
        chat::handle_say2(&mut world, 1, &line(ty, "hi"));
        assert!(drain(&mut listener_rx).is_empty(), "{ty:?} is closed");
        assert_eq!(
            ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
            vec![sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED],
            "{ty:?} refused with SM 147"
        );
    }

    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME).into();
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .access_level = world.data.admin.highest_level();
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::Party, "hi"));
    assert!(
        drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "a jailed GM still has party chat"
    );
}

/// `ChatGeneral` goes through `forEachVisibleObjectInRange`: same instance,
/// and a 3D distance of at most 1250.
#[test]
fn general_chat_counts_height_and_stays_in_its_instance() {
    let (mut world, ..) = test_world();
    let _speaker = ingame_player(&mut world, 1, 2001, 0, 0, 0);
    let mut near = ingame_player(&mut world, 2, 2002, 1000, 0, 0);
    // 1000 across and 1000 up: 1414 away in 3D, though 1000 in 2D.
    let mut above = ingame_player(&mut world, 3, 2003, 1000, 0, 1000);
    let mut instanced = ingame_player(&mut world, 4, 2004, 1000, 0, 0);
    world
        .objects
        .add_components(&2004, model::components::space::InstanceId(5));
    for rx in [&mut near, &mut above, &mut instanced] {
        drain(rx);
    }

    chat::handle_say2(&mut world, 1, &line(ChatType::General, "hi"));
    assert!(drain(&mut near).iter().any(|p| p[0] == opcodes::SAY2));
    assert!(drain(&mut above).is_empty(), "too far once height counts");
    assert!(drain(&mut instanced).is_empty(), "another instance");
}

/// Shout and Trade compare `getMapRegionLocId`, which several regions share,
/// and require the speaker's instance.
#[test]
fn shout_and_trade_reach_every_region_of_the_same_loc_id() {
    use crate::data::map_region::{MapRegion, MapRegionData};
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
    let _speaker = ingame_player(&mut world, 1, 2001, 0, 0, 0);
    let mut same_loc = ingame_player(&mut world, 2, 2002, 40_000, 0, 0);
    let mut other_loc = ingame_player(&mut world, 3, 2003, 80_000, 0, 0);
    let mut instanced = ingame_player(&mut world, 4, 2004, 40_000, 100, 0);
    world
        .objects
        .add_components(&2004, model::components::space::InstanceId(5));
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .level = 40;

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
    let pkts = drain(&mut rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_2]
    );
    assert!(pkts.iter().any(|p| contains_utf16(p, "Player is in jail.")));
    assert!(drain(&mut listener_rx).is_empty());
    world
        .objects
        .get_component_mut::<Player>(&2002)
        .unwrap()
        .jailed = false;

    // Chat-banned receiver: the message-refusal notice, on any channel list.
    chat_ban(&mut world, 2002);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &whisper);
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE]
    );
    assert!(drain(&mut listener_rx).is_empty());
    assert!(crate::game_loop::moderation::punishment::stop_punishment(
        &mut world,
        "2002",
        crate::model::punishment::PunishmentAffect::Character,
        crate::model::punishment::PunishmentType::ChatBan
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
    let pkts = drain(&mut rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::S1_2]
    );
    assert!(
        pkts.iter()
            .any(|p| contains_utf16(p, "Player is in offline mode."))
    );
}

/// `MinimumChatLevel` on whispers: a low character cannot start a
/// conversation but may answer someone who whispered to them.
#[test]
fn a_low_level_character_may_answer_a_whisper_but_not_start_one() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    world.cfg.general.minimum_chat_level = 30;
    world
        .objects
        .get_component_mut::<Player>(&2001)
        .unwrap()
        .level = 10;
    drain(&mut rx);
    drain(&mut listener_rx);

    chat::handle_say2(&mut world, 1, &line(ChatType::Whisper, "hi"));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::NON_PREMIUM_USERS_LV_S1_OR_LOWER_CAN_RESPOND_TO_A_WHISPER_BUT_CANNOT_INITIATE_IT]
    );
    assert!(drain(&mut listener_rx).is_empty());

    // 2002 whispers first; 2001 is now free to answer.
    chat::handle_say2(
        &mut world,
        2,
        &say2_body("you there?", ChatType::Whisper.client_id(), Some("P2001")),
    );
    drain(&mut rx);
    drain(&mut listener_rx);
    chat::handle_say2(&mut world, 1, &line(ChatType::Whisper, "yes"));
    assert!(
        drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == opcodes::SAY2),
        "the answer is delivered"
    );
}

/// `ChatPetition` outside a consultation answers SM 745 instead of dropping
/// the line in silence.
#[test]
fn petition_chat_outside_a_consultation_is_answered() {
    let (mut world, ..) = test_world();
    let (mut rx, mut listener_rx) = two_players(&mut world);
    drain(&mut rx);
    drain(&mut listener_rx);

    chat::handle_say2(&mut world, 1, &line(ChatType::PetitionPlayer, "help"));
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_ARE_CURRENTLY_NOT_IN_A_PETITION_CHAT]
    );
    assert!(drain(&mut listener_rx).is_empty());
}
