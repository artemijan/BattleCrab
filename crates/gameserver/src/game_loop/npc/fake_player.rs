//! Fake players (Mobius `Custom/FakePlayers.ini`, `EnableFakePlayers` — False
//! on this dist): NPCs whose template carries a `<fakePlayer>` holder.
//!
//! Ported here: their look (`FakePlayerInfo`, a `CharInfo` in place of
//! `NpcInfo`, and `Npc.sendInfo`'s private-store title),
//! `FakePlayerChatManager` (a whisper answered from `FakePlayerChatData.xml`,
//! `//fakechat`), and the shared pieces of the name lookups that consult
//! `FakePlayerData` (whisper, block, party, trade, duel, post, vote, clan and
//! friend invites, couple actions): each such request is played out against the fake player
//! and refused ten seconds later. Their AI, their combat and kill rewards and
//! their shots are not ported.
//!
//! With the system off no template keeps a holder and `FakePlayerData` is
//! empty, so none of this is reached.

use crate::data::fake_player_data::{ChatSearch, FakePlayerInfo};
use crate::enums::ChatType;
use crate::game_loop::character::requests;
use crate::game_loop::helpers;
use crate::model::components::space::{Collision, Position};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `FakePlayerChatManager.MIN_DELAY` / `MAX_DELAY`.
const MIN_DELAY_MS: i32 = 5000;
const MAX_DELAY_MS: i32 = 15000;
/// The fake-player branches' `ThreadPool.schedule(() -> scheduleDeny(..), 10000)`.
const DENY_DELAY_MS: u64 = 10_000;

/// Which request a scheduled refusal answers (each Java packet's own
/// `scheduleDeny`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyKind {
    /// `RequestJoinParty`.
    Party,
    /// `TradeRequest`.
    Trade,
    /// `RequestDuelStart`.
    Duel,
    /// `RequestJoinPledge`.
    Pledge,
    /// `RequestFriendInvite`.
    Friend,
    /// `SocialAction.useCoupleSocial`.
    Couple,
}

/// The `<fakePlayer>` holder of the NPC `npc_oid` (`getTemplate().
/// getFakePlayerInfo()`), `None` for any other object (`isFakePlayer()`).
pub(crate) fn info(world: &World, npc_oid: i32) -> Option<&FakePlayerInfo> {
    // No template registered (the system off): skip the template lookup on
    // every NPC info.
    if world.data.npc_data.fake_players().is_empty() {
        return None;
    }
    super::npc_template(world, npc_oid)?.fake_player.as_deref()
}

/// `FakePlayerData.isTalkable(name)` and, when it is, `getProperName(name)`:
/// the fake player's name as written.
pub(crate) fn talkable_name(world: &World, name: &str) -> Option<String> {
    let data = world.data.npc_data.fake_players();
    if !data.is_talkable(name) {
        return None;
    }
    data.proper_name(name).map(str::to_string)
}

/// `object.getName()` of any world object — a player's name or an NPC's —
/// for the lookups that start from an object id (`TradeRequest`,
/// `RequestVoteNew`, `RequestJoinPledge`).
pub(crate) fn object_name(world: &World, oid: i32) -> Option<String> {
    if let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) {
        return Some(p.name.clone());
    }
    super::npc_template(world, oid).map(|t| t.name.clone())
}

/// `World.getVisibleObjectsInRange(player, Npc.class, range)` holding one
/// whose `getName()` is `name`.
pub(crate) fn npc_named_in_range(world: &World, viewer: i32, name: &str, range: f64) -> bool {
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, viewer) else {
        return false;
    };
    let instance = helpers::instance_of(world, viewer);
    world.npcs_visible_from(region).into_iter().any(|npc| {
        npc != viewer
            && helpers::instance_of(world, npc) == instance
            && super::npc_template(world, npc).is_some_and(|t| t.name == name)
            && crate::geo::distance::within_3d(world, viewer, npc, range)
    })
}

/// `player.blockRequest()` and the 10 s `scheduleDeny`.
pub(crate) fn schedule_deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    requests::block_request(world, oid);
    let at = world.tick + ms_to_ticks(DENY_DELAY_MS);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerDeny {
            object_id: oid,
            kind,
            name: name.to_string(),
        },
    );
}

/// The `scheduleDeny` bodies: the refusal, then `onTransactionResponse()`.
pub(crate) fn deny(world: &mut World, oid: i32, kind: DenyKind, name: &str) {
    if world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_none()
    {
        return;
    }
    let text = || [SmParam::Text(name.to_string())];
    match kind {
        DenyKind::Party => {
            let id = if world
                .objects
                .has_component::<crate::model::components::social::PartyRef>(&oid)
            {
                sm_ids::THE_PLAYER_DECLINED_TO_JOIN_YOUR_PARTY
            } else {
                sm_ids::THE_PARTY_HAS_DISPERSED
            };
            helpers::send_sm_to_player(world, oid, id, &[]);
        }
        DenyKind::Trade => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DENIED_YOUR_REQUEST_TO_TRADE,
            &text(),
        ),
        DenyKind::Duel => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &text(),
        ),
        DenyKind::Pledge => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::S1_DID_NOT_RESPOND_INVITATION_TO_THE_CLAN_HAS_BEEN_CANCELLED,
            &text(),
        ),
        DenyKind::Friend => helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_FAILED_TO_ADD_A_FRIEND_TO_YOUR_FRIENDS_LIST,
            &[],
        ),
        DenyKind::Couple => {
            helpers::send_sm_to_player(world, oid, sm_ids::THE_COUPLE_ACTION_WAS_DENIED, &[]);
        }
    }
    requests::on_transaction_response(world, oid);
}

/// The live NPC of the fake player `fpc_name` (`SpawnTable.getAnySpawn(
/// getNpcIdByName(name)).getLastSpawn()`).
fn spawned_npc(world: &World, fpc_name: &str) -> Option<i32> {
    let npc_id = world
        .data
        .npc_data
        .fake_players()
        .npc_id_by_name(fpc_name)?;
    world.npcs_with_id(npc_id).first().copied()
}

/// `FakePlayerChatManager.sendChat`: the fake player whispers `message` to
/// `player` — `CreatureSay(npc, WHISPER, fpcName, message)`, whose whisper
/// tail is a 0 mask and the NPC's level. Nothing without a spawned NPC.
pub(crate) fn send_chat(world: &World, player: i32, fpc_name: &str, message: &str) {
    let Some(npc) = spawned_npc(world, fpc_name) else {
        return;
    };
    let level = super::npc_template(world, npc).map_or(0, |t| t.level);
    let say = sp::creature_say(npc, ChatType::Whisper, fpc_name, message, Some((0, level)));
    helpers::send_to_player(world, player, say.clone());
    // `CreatureSay.runImpl`: the receiver's snoopers see it too.
    crate::game_loop::social::chat::mirror_say(world, player, &say);
}

/// `FakePlayerChatManager.manageChat(player, fpcName, message)`: the answer
/// comes 5 to 15 seconds later.
pub(crate) fn manage_chat(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    let delay = world.draw_range(MIN_DELAY_MS, MAX_DELAY_MS);
    let at = world.tick + ms_to_ticks(delay);
    world.scheduler.schedule(
        at,
        ScheduledTask::FakePlayerChat {
            object_id: player,
            fpc_name: fpc_name.to_string(),
            message: message.to_string(),
        },
    );
}

/// `Rnd.nextBoolean() ? a : Rnd.nextBoolean() ? b : c`.
fn pick3<'a>(world: &World, a: &'a str, b: &'a str, c: &'a str) -> &'a str {
    if world.draw(2) == 0 {
        a
    } else if world.draw(2) == 0 {
        b
    } else {
        c
    }
}

/// `FakePlayerChatManager.manageResponce`: the "can you see me" question,
/// then every matching row of the table (this fake player's or `ALL`'s)
/// answers with one of its answers — each match sends its own line.
pub(crate) fn manage_response(world: &mut World, player: i32, fpc_name: &str, message: &str) {
    if world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_none()
    {
        return;
    }
    let text = message.to_lowercase();
    if text.contains("can you see me")
        && let Some(npc) = spawned_npc(world, fpc_name)
    {
        let line = if crate::geo::distance::distance_2d(world, npc, player)
            .is_some_and(|d| d < 3000.0)
        {
            let pos = |oid| world.objects.get_component::<Position>(&oid).copied();
            let sees = matches!((pos(npc), pos(player)), (Some(from), Some(to))
                if crate::game_loop::space::position::can_see_object(world, npc, &from, player, &to));
            let invisible = world
                .objects
                .get_component::<crate::model::components::player::AdminFlags>(&player)
                .is_some_and(|f| f.hidden);
            if sees && !invisible {
                pick3(world, "i am not blind", "of course i can", "yes")
            } else {
                pick3(
                    world,
                    "i know you are around",
                    "not at the moment :P",
                    "no, where are you?",
                )
            }
        } else {
            pick3(world, "nope, can't see you", "nope", "no")
        };
        send_chat(world, player, fpc_name, line);
        return;
    }
    let rows: Vec<_> = world
        .data
        .npc_data
        .fake_players()
        .chat()
        .iter()
        .filter(|row| row.fpc_name == fpc_name || row.fpc_name == "ALL")
        .filter(|row| {
            let first = row.search_text.first().map_or("", String::as_str);
            match row.search {
                ChatSearch::Equals => text == first,
                ChatSearch::StartsWith => text.starts_with(first),
                ChatSearch::Contains => row.search_text.iter().all(|w| text.contains(w.as_str())),
                ChatSearch::Other => false,
            }
        })
        .map(|row| row.answers.clone())
        .collect();
    for answers in rows {
        let pick = world.draw(answers.len() as i32) as usize;
        if let Some(answer) = answers.get(pick) {
            send_chat(world, player, fpc_name, answer);
        }
    }
}

/// `ChatWhisper`'s fake-player branch (`FAKE_PLAYERS_ENABLED &&
/// getProperName(target) != null`): `None` when `target` names no fake
/// player, else handled — a talkable one with `FakePlayerChat` on gets the
/// echo (`CreatureSay(activeChar, null, "->" + name, …)`: the GM bit and the
/// level as the mask) and an answer later; with the chat off it is message
/// refusal; a mute one is not online.
pub(crate) fn whisper(
    world: &mut World,
    client_id: u32,
    sender: i32,
    target: &str,
    text: &str,
) -> Option<()> {
    if !world.cfg.custom_misc.fake_players_enabled {
        return None;
    }
    let name = world
        .data
        .npc_data
        .fake_player_proper_name(target)?
        .to_string();
    if !world.data.npc_data.fake_players().is_talkable(target) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        return Some(());
    }
    if !world.cfg.custom_misc.fake_player_chat {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PERSON_IS_IN_MESSAGE_REFUSAL_MODE,
        );
        return Some(());
    }
    let level = world
        .objects
        .get_component::<crate::model::Player>(&sender)
        .map(|p| p.level)?;
    let mask = if helpers::is_gm(world, sender) {
        0x10
    } else {
        0
    };
    let echo_name = format!("->{name}");
    let echo = sp::creature_say(
        sender,
        ChatType::Whisper,
        &echo_name,
        text,
        Some((mask, level)),
    );
    helpers::send_to_client(world, client_id, echo.clone());
    crate::game_loop::social::chat::ChatLine {
        packet: &echo,
        chat_type: ChatType::Whisper,
        name: &echo_name,
        text,
    }
    .mirror(world, sender);
    manage_chat(world, sender, &name, text);
    Some(())
}

/// `new FakePlayerInfo(npc)`: the fake player drawn as a player.
pub(crate) fn info_bytes(world: &World, npc_oid: i32) -> Option<bytes::Bytes> {
    let fpc = info(world, npc_oid)?;
    let mut v = crate::model::npc::NpcView::of(&world.objects, npc_oid)?;
    v.in_water = crate::game_loop::space::visibility::in_water_zone(world, npc_oid);
    let t = v.npc.template(world)?;
    let clan = world.clans.get(&fpc.clan_id);
    let collision = world
        .objects
        .get_component::<Collision>(&npc_oid)
        .map_or((t.collision_radius, t.collision_height), |c| {
            (c.radius, c.height)
        });
    let visuals = crate::game_loop::abnormal::visual_effects(world, npc_oid);
    Some(bytes::Bytes::from(sp::fake_player_info(
        &v, t, fpc, clan, collision, &visuals,
    )))
}

/// `Npc.sendInfo`'s private-store support: the store title a fake player
/// with a `privateStoreType` and a message shows (1 sell, 3 buy, 5
/// manufacture, 8 package sell).
pub(crate) fn store_message(world: &World, npc_oid: i32) -> Option<Vec<u8>> {
    let fpc = info(world, npc_oid)?;
    let message = fpc.private_store_message.as_str();
    if fpc.private_store_type <= 0 || message.is_empty() {
        return None;
    }
    match fpc.private_store_type {
        1 => Some(sp::msg_sell(npc_oid, message)),
        3 => Some(sp::msg_buy(npc_oid, message)),
        5 => Some(sp::recipe_shop_msg(npc_oid, message)),
        8 => Some(sp::ex_private_store_whole_msg(npc_oid, message)),
        _ => None,
    }
}
