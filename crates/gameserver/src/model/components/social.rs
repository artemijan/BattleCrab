//! Party, matching room, transaction requests, friends, duels and quests.

use bevy_ecs::component::Component;
use std::collections::HashMap;

/// Party membership — **present only while in a party**; the value keys
/// `World.parties`. The party's member list is the authority on membership,
/// this is the O(1) back-pointer (Java `Player._party`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyRef(pub u32);

/// What a `PendingRequest` is asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    /// An `AskJoinParty` is on the target's screen; answering joins this party.
    PartyInvite { party_id: u32 },
    /// A `FriendAddRequest` is on the target's screen.
    FriendInvite,
    /// An `AskJoinPledge` is on the target's screen; answering joins the
    /// inviter's clan. `pledge_type` rides along (Java keeps it on the stored
    /// `RequestJoinPledge` packet) — only 0 (main pledge) is accepted until
    /// sub-units land (G18 slice 6).
    ClanInvite { clan_id: i32, pledge_type: i32 },
    /// An `AskJoinAlly` is on the target clan leader's screen; accepting puts
    /// their whole clan into `ally_id`'s alliance.
    AllyInvite { ally_id: i32 },
    /// An `ExAskJoinPartyRoom` is on the target's screen; accepting puts them
    /// into the inviter's party matching room (G30).
    PartyRoomInvite { room_id: i32 },
    /// An `ExAskJoinMPCC` is on the target party leader's screen; accepting
    /// puts their party into the requestor's command channel (created on
    /// accept if the requestor's party isn't in one yet — Java re-derives
    /// everything from the requestor, so no channel id rides along).
    CommandChannelInvite,
    /// An `ExDuelAskStart` is on the target's screen (the party flag rides on
    /// the answer packet, as in Java).
    Duel,
    /// Java `Player.blockRequest()`: a request to a talkable fake player,
    /// which no one will answer. `other` is 0; the `FakePlayerDeny` task
    /// clears it.
    FakePlayer,
    /// A `TradeRequest` is on the target's screen (`onTransactionRequest`):
    /// the requester is busy for the timeout, the target holds a
    /// `PendingTrade`.
    Trade,
}

/// Java `Player._surveillanceList`: the ids a player watches, at most 10, in
/// the order they joined (see `social::surveillance` for the shown order).
#[derive(Component, Debug, Clone, Default)]
pub struct Surveillance(pub Vec<i32>);

/// Java `ContactList._contacts`: the mail window's favourite names, at most
/// 100, restored at load.
#[derive(Component, Debug, Clone, Default)]
pub struct Contacts(pub Vec<String>);

/// Java `Player._multiSocialAction` / `_multiSocialTarget`: the couple
/// social this player asked `partner` for, until the answer clears it (only
/// the answer does, so an unanswered ask stays).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoupleRequest {
    pub social_id: i32,
    pub partner: i32,
}

/// The `NextAction(ARRIVED, MOVE_TO, …)` a couple ask waits on while either
/// side is busy: `ExAskCoupleAction` goes to `partner` when this player's
/// walk ends.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingCoupleAsk {
    pub social_id: i32,
    pub partner: i32,
}

/// Which request a fake player turns down, for its deny message
/// (`scheduleDeny` in each Java packet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakePlayerRequest {
    Party,
    Trade {
        name: String,
    },
    Duel {
        name: String,
    },
    Friend,
    /// Java names whatever the inviter targets when the denial fires.
    Clan,
    CoupleAction,
}

/// Display mirror of "this player is in a party matching room" (G30), for the
/// `UserInfo`/`CharInfo` CLAN-block byte Java reads off
/// `Player.isInMatchingRoom()`. The **authority is `World.matching_rooms`** —
/// this component exists only because the packet builders take a component
/// view, and it is written in exactly one place
/// (`game_loop::party::rooms`'s join/leave helpers).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InMatchingRoom;

/// The one outstanding transaction-request slot — **present only while a
/// request is in flight**, on *both* sides (Java splits this across
/// `Player._requests`, `_activeRequester` and `_requestExpireTime`; one slot
/// covers them because a busy player answers "C1 is on another task" either
/// way). Cleared by the answer, the `RequestTimeout` task (seq-guarded), or
/// either side leaving the world.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRequest {
    pub kind: RequestKind,
    /// The other side (target for the requestor, requestor for the target).
    pub other: i32,
    /// True on the side that must answer (got the Ask/FriendAddRequest).
    pub answerer: bool,
    pub seq: u64,
}

/// Friend-list snapshot (`Player._friendList` + the name/level/class data
/// Java pulls from `CharInfoTable`), loaded with the character. Online
/// status is always read live from `World`, never from here.
#[derive(Component, Debug, Clone, Default)]
pub struct Friends(pub Vec<crate::db::FriendInfo>);

/// `Player._duelState` while in a duel (`DUELSTATE_NODUEL` is the absence
/// of [`DuelRef`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DuelState {
    #[default]
    Duelling,
    Dead,
    Winner,
    Interrupted,
}

/// `Player._isInDuel`, `_duelId` and `_duelState`: set by `setInDuel(id)`
/// when the duel starts (not during the countdown, which is
/// [`StartingDuel`]) and cleared by `setInDuel(0)`.
#[derive(Component, Debug, Clone, Copy)]
pub struct DuelRef {
    pub id: u32,
    pub state: DuelState,
}

impl DuelRef {
    pub fn duelling(id: u32) -> Self {
        Self {
            id,
            state: DuelState::Duelling,
        }
    }
}

/// `Player._startingDuel`: from the duel's creation until `setInDuel`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StartingDuel;

/// Quest progress (Java `Player._quests`), keyed by quest name — the same
/// key the `character_quests` rows and the `Quest <Name> …` bypasses use.
/// Loaded with the character; mutated only through the quest engine
/// (`game_loop/quests.rs`), which mirrors every change to the DB.
#[derive(Component, Debug, Clone, Default)]
pub struct Quests(pub HashMap<String, crate::model::quest::QuestState>);

/// Live quest-timer generations, keyed by `(quest name, timer name)` — the
/// cancellation side of `ScheduledTask::QuestTimer` (a fired task whose seq
/// no longer matches is stale). Starting a timer bumps the seq; so does
/// cancelling (Java's `QuestTimer.cancel`). Not persisted, like Java.
#[derive(Component, Debug, Clone, Default)]
pub struct QuestTimerSeqs(pub HashMap<(&'static str, String), u64>);

/// Java `AdenaDistributionRequest`, one per participant: who opened the
/// window, the members it opened for, and the distributor's adena instance
/// and count at the time. No timeout is ever scheduled for it.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct AdenaDistribution {
    pub distributor: i32,
    pub players: Vec<i32>,
    pub adena_object_id: i32,
    pub adena_count: i64,
}
