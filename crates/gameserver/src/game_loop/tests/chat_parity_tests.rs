//! `Say2` and the `handlers/chat/channels/*` handlers against Essence: the
//! disconnects, the handlers' own chat-ban and jail checks, the block list on
//! party and clan chat, `ChatWhisper`'s refusals, `ChatUniversal`,
//! `ChatPetition` and the 3D general-chat radius.

use super::*;
use crate::enums::ChatType;
use crate::game_loop::moderation::punishment;
use crate::game_loop::social::chat::{self, block_list};
use crate::model::Player;
use crate::model::components::player::AdminFlags;
use crate::model::punishment::{PunishmentAffect, PunishmentType};
use crate::network::server_packets::sm_ids;

fn say(world: &mut World, client_id: u32, text: &str, ty: ChatType, target: Option<&str>) {
    chat::handle_say2(world, client_id, &say2_body(text, ty.client_id(), target));
}

fn heard(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter()
        .filter(|p| p[0] == server_packets::opcodes::SAY2)
        .map(|p| parse_creature_say(p).3)
        .collect()
}

fn chat_ban(world: &mut World, oid: i32) {
    punishment::start_punishment(
        world,
        oid.to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        0,
        "test".into(),
        "gm".into(),
    );
}

fn player_mut(world: &mut World, oid: i32) -> &mut Player {
    world.objects.get_component_mut::<Player>(&oid).unwrap()
}

/// An unknown channel id and an empty line both disconnect, as Java does.
#[test]
fn an_unknown_channel_or_empty_text_disconnects() {
    for (text, ty) in [("hi", 26), ("", 0)] {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        drain(&mut rx);
        chat::handle_say2(&mut world, 1, &say2_body(text, ty, None));
        assert!(!world.clients.contains_key(&1), "{text:?} on {ty}");
    }
}

/// A channel with no Java handler (`FRIEND`) is accepted and dropped: no
/// disconnect, nothing heard.
#[test]
fn a_channel_without_a_handler_is_dropped() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    say(&mut world, 1, "hi", ChatType::Friend, None);
    assert!(world.clients.contains_key(&1));
    assert!(heard(&drain(&mut rx)).is_empty());
}

/// `Say2` lets a chat-banned player's `.` line through to the handler. On a
/// `BanChatChannels` channel the handler refuses it with sm 966; party chat is
/// not on the shipped list, so the line is said.
#[test]
fn a_chat_banned_dot_line_reaches_the_handler() {
    let (mut world, ..) = test_world();
    world.cfg.chat_filter.ban_chat_channels = [ChatType::Shout].into_iter().collect();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    chat_ban(&mut world, 3001);
    drain(&mut a);
    drain(&mut b);

    say(&mut world, 1, ".x", ChatType::Shout, None);
    assert!(has_sm(&drain(&mut a), sm_ids::CHAT_BAN_TIME_WILL_INCREASE));
    assert!(heard(&drain(&mut b)).is_empty());

    say(&mut world, 1, ".x", ChatType::Party, None);
    assert_eq!(heard(&drain(&mut b)), vec![".x".to_string()]);

    // Without the `.`, `Say2` itself drops the line.
    say(&mut world, 1, "x", ChatType::Party, None);
    assert!(heard(&drain(&mut b)).is_empty());
}

/// The handlers' jail check covers party chat (which `Say2`'s four-channel
/// gate does not), with sm 147 and a GM escape.
#[test]
fn a_jailed_player_cannot_party_chat_but_a_jailed_gm_can() {
    let (mut world, ..) = admin_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    player_mut(&mut world, 3001).jailed = true;
    drain(&mut a);
    drain(&mut b);

    say(&mut world, 1, "out", ChatType::Party, None);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::CHATTING_IS_CURRENTLY_PROHIBITED
    ));
    assert!(heard(&drain(&mut b)).is_empty());

    player_mut(&mut world, 3001).access_level = 100;
    say(&mut world, 1, "out", ChatType::Party, None);
    assert_eq!(heard(&drain(&mut b)), vec!["out".to_string()]);
}

/// Party and clan chat skip a member who blocks the speaker; alliance chat
/// has no block filter.
#[test]
fn party_and_clan_chat_skip_a_member_who_blocks_the_speaker() {
    let (mut world, ..) = test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    make_party(&mut world, &[3001, 3002], LootRule::FindersKeepers);
    let mut clan = test_clan(700, 3001);
    clan.ally_id = 700;
    for oid in [3001, 3002] {
        clan.members.push(clan_member(oid, &format!("P{oid}")));
        player_mut(&mut world, oid).clan_id = 700;
    }
    world.clans.insert(700, clan);
    world.block_lists.entry(3002).or_default().insert(3001);
    drain(&mut a);
    drain(&mut b);

    say(&mut world, 1, "p", ChatType::Party, None);
    say(&mut world, 1, "c", ChatType::Clan, None);
    say(&mut world, 1, "a", ChatType::Alliance, None);
    assert_eq!(heard(&drain(&mut b)), vec!["a".to_string()]);
    assert_eq!(heard(&drain(&mut a)), vec!["p", "c", "a"]);
}

/// General chat reaches 1250 in 3D: a listener straight overhead past that
/// hears nothing.
#[test]
fn general_chat_measures_in_3d() {
    let (mut world, ..) = test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut near = ingame_player(&mut world, 2, 3002, 0, 0, 1200);
    let mut above = ingame_player(&mut world, 3, 3003, 0, 0, 1300);
    drain(&mut a);
    drain(&mut near);
    drain(&mut above);
    say(&mut world, 1, "hi", ChatType::General, None);
    assert_eq!(heard(&drain(&mut near)), vec!["hi".to_string()]);
    assert!(heard(&drain(&mut above)).is_empty());
    assert_eq!(heard(&drain(&mut a)), vec!["hi".to_string()]);
}

/// `ChatWhisper`: a jailed receiver, an offline shop and a chat-banned
/// receiver each get their own refusal.
#[test]
fn whisper_refusals_follow_java() {
    let (mut world, ..) = test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    drain(&mut a);

    player_mut(&mut world, 3002).jailed = true;
    say(&mut world, 1, "hi", ChatType::Whisper, Some("P3002"));
    assert!(
        drain(&mut a)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
    );
    player_mut(&mut world, 3002).jailed = false;

    chat_ban(&mut world, 3002);
    drain(&mut a);
    say(&mut world, 1, "hi", ChatType::Whisper, Some("P3002"));
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE
    ));

    // An offline shop is still in the world, so it is "in offline mode",
    // not "not online".
    let _c = ingame_player(&mut world, 3, 3003, 200, 0, 0);
    world.clients.remove(&3);
    world.offline_traders.insert(
        3003,
        crate::game_loop::commerce::offline_trade::OfflineTrader {
            start_time_millis: 0,
        },
    );
    drain(&mut a);
    say(&mut world, 1, "hi", ChatType::Whisper, Some("P3003"));
    let pkts = drain(&mut a);
    assert!(!has_sm(&pkts, sm_ids::THAT_PLAYER_IS_NOT_ONLINE));
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
    );
}

/// Below `MinimumChatLevel` a player may answer a whisper but not start one.
#[test]
fn a_low_level_player_may_only_answer_a_whisper() {
    let (mut world, ..) = test_world();
    world.cfg.general.minimum_chat_level = 10;
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    player_mut(&mut world, 3001).level = 5;
    player_mut(&mut world, 3002).level = 40;
    drain(&mut a);
    drain(&mut b);

    say(&mut world, 1, "first", ChatType::Whisper, Some("P3002"));
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::WHISPER_CANNOT_BE_INITIATED_BELOW_LEVEL_S1
    ));
    assert!(heard(&drain(&mut b)).is_empty());

    say(&mut world, 2, "hello", ChatType::Whisper, Some("P3001"));
    drain(&mut a);
    drain(&mut b);
    say(&mut world, 1, "answer", ChatType::Whisper, Some("P3002"));
    assert_eq!(heard(&drain(&mut b)), vec!["answer".to_string()]);
}

/// The whisper mask carries the clan bit for two clan mates.
#[test]
fn the_whisper_mask_marks_a_clan_mate() {
    let (mut world, ..) = test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    world.clans.insert(700, test_clan(700, 3001));
    for oid in [3001, 3002] {
        player_mut(&mut world, oid).clan_id = 700;
    }
    drain(&mut a);
    drain(&mut b);
    say(&mut world, 1, "hi", ChatType::Whisper, Some("P3002"));
    let pkts = drain(&mut b);
    let line = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::SAY2)
        .unwrap();
    assert_eq!(parse_creature_say(line).4.map(|t| t.0), Some(0x02));
}

/// A silenced GM refuses whispers, except from a player they whispered
/// while `SilenceModeExclude` is on. Silence mode is not message refusal:
/// general chat still reaches the GM.
#[test]
fn silence_mode_exclusions_and_general_chat() {
    let (mut world, ..) = test_world();
    world.cfg.character.silence_mode_exclude = true;
    let mut gm = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
    world.objects.add_components(
        &3001,
        AdminFlags {
            silence: true,
            ..Default::default()
        },
    );
    drain(&mut gm);
    drain(&mut b);

    say(&mut world, 2, "before", ChatType::Whisper, Some("P3001"));
    assert!(has_sm(&drain(&mut b), sm_ids::THAT_PLAYER_IS_NOT_ONLINE));

    say(&mut world, 1, "hi", ChatType::Whisper, Some("P3002"));
    drain(&mut gm);
    say(&mut world, 2, "after", ChatType::Whisper, Some("P3001"));
    assert_eq!(heard(&drain(&mut gm)), vec!["after".to_string()]);

    assert!(!block_list::is_blocked(&world, 3001, 3002));
    say(&mut world, 2, "open", ChatType::General, None);
    assert_eq!(heard(&drain(&mut gm)), vec!["open".to_string()]);
}

/// `ChatUniversal`: premium only (the refusal wrongly names L-Coins, as in
/// Java), everyone hears it, and the world chat's interval applies to it in
/// its own map; a GM skips the window.
#[test]
fn universal_chat_needs_premium_and_has_its_own_window() {
    let (mut world, ..) = test_world();
    world.cfg.general.world_chat_interval_secs = 20;
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut far = ingame_player(&mut world, 2, 3002, 90_000, 0, 0);
    drain(&mut a);
    drain(&mut far);

    say(&mut world, 1, "u", ChatType::Universal, None);
    assert!(has_sm(&drain(&mut a), sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS));

    world.cfg.premium.enabled = true;
    let account = player_mut(&mut world, 3001).account.to_lowercase();
    world
        .premium
        .insert(account, commons::util::now_millis() + 86_400_000);
    say(&mut world, 1, "u", ChatType::Universal, None);
    assert_eq!(heard(&drain(&mut far)), vec!["u".to_string()]);
    assert!(world.world_chat_reuse.is_empty(), "its own map");

    drain(&mut a);
    say(&mut world, 1, "again", ChatType::Universal, None);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_HAVE_S1_SEC_UNTIL_YOU_ARE_ABLE_TO_USE_WORLD_CHAT
    ));
    assert!(heard(&drain(&mut far)).is_empty());
}

/// `ChatPetition` outside a consultation: sm 745.
#[test]
fn petition_chat_outside_a_consultation() {
    let (mut world, ..) = test_world();
    let mut a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut a);
    say(&mut world, 1, "help", ChatType::PetitionPlayer, None);
    assert!(has_sm(
        &drain(&mut a),
        sm_ids::YOU_ARE_NOT_IN_THE_GLOBAL_SUPPORT_CHAT
    ));
}

/// `ChatGeneral`'s voiced split: one token is the whole rest of the line, two
/// or more split at the first separator and keep the rest as written.
#[test]
fn the_voiced_split_follows_java() {
    assert_eq!(chat::split_voiced(".online"), ("online", None));
    assert_eq!(chat::split_voiced(".online "), ("online ", None));
    assert_eq!(chat::split_voiced(".bank  12"), ("bank", Some(" 12")));
    assert_eq!(chat::split_voiced(". x"), ("", Some("x")));
}
