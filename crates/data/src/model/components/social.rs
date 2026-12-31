//! Party, matching room, transaction requests, friends, duels and quests.

use bevy_ecs::component::Component;
use rustc_hash::FxHashMap;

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
    /// An `AskJoinPledge` is on the target's screen; answering joins the
    /// inviter's clan. `pledge_type` rides along (Java keeps it on the stored
    /// `RequestJoinPledge` packet) — only 0 (main pledge) is accepted until
    /// sub-units land (G18 slice 6).
    ClanInvite { clan_id: i32, pledge_type: i32 },
    /// An `AskJoinAlly` is on the target clan leader's screen; accepting puts
    /// their whole clan into `ally_id`'s alliance.
    AllyInvite { ally_id: i32 },
}

/// What an [`ActiveRequest`] is asking. A duel between parties is a kind of its
/// own: its answer says which of the two it accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionKind {
    Trade,
    Friend,
    Duel,
    PartyDuel,
    CommandChannel,
    PartyRoom,
}

/// Java `Player._activeRequester`, with what was asked, which Java does not
/// keep (see `game_loop::character::requests`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveRequest {
    pub requester: i32,
    pub kind: TransactionKind,
}

/// Display mirror of "this player is in a party matching room" (G30), for the
/// `UserInfo`/`CharInfo` CLAN-block byte Java reads off
/// `Player.isInMatchingRoom()`. The **authority is `World.matching_rooms`** —
/// this component exists only because the packet builders take a component
/// view, and it is written in exactly one place
/// (`game_loop::party::rooms`'s join/leave helpers).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InMatchingRoom;

/// The party invite slot — **present only while an invite is in flight**, on
/// *both* sides (Java `Player._requests` with `PartyRequest`). Clan and
/// alliance invites keep the same shape in their own slot,
/// [`PendingPartnerRequest`]. Cleared by the answer, the `RequestTimeout`
/// task (seq-guarded), or either side leaving the world. Trades, friend,
/// duel, command-channel and party-room requests use Java's
/// `_activeRequester` state instead (`game_loop::character::requests`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRequest {
    pub kind: RequestKind,
    /// The other side (target for the requestor, requestor for the target).
    pub other: i32,
    /// True on the side that must answer (got the Ask/FriendAddRequest).
    pub answerer: bool,
    pub seq: u64,
}

/// Java `RequestPartner`: the clan and alliance invite slot, apart from the
/// party one ([`PendingRequest`]), so a pending party invite does not make a
/// clan invite "on another task", nor the other way round.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingPartnerRequest(pub PendingRequest);

/// Friend-list snapshot (`Player._friendList` + the name/level/class data
/// Java pulls from `CharInfoTable`), loaded with the character. Online
/// status is always read live from `World`, never from here.
#[derive(Component, Debug, Clone, Default)]
pub struct Friends(pub Vec<crate::model::char_data::FriendInfo>);

/// Java `Player._whisperers`: the ids of everyone who has whispered to this
/// player this session. `ChatWhisper` lets a character below
/// `MinimumChatLevel` answer one of them. Present once the first whisper
/// arrives.
#[derive(Component, Debug, Clone, Default)]
pub struct Whisperers(pub rustc_hash::FxHashSet<i32>);

/// The memos this player wrote on friends and blocked characters, keyed by
/// the other character's id (Java `CharInfoTable._memos`, this player's row).
#[derive(Component, Debug, Clone, Default)]
pub struct FriendMemos(pub FxHashMap<i32, String>);

impl FriendMemos {
    /// The memo on `other`, empty for none.
    #[must_use]
    pub fn of(&self, other: i32) -> String {
        self.0.get(&other).cloned().unwrap_or_default()
    }

    /// Java `CharInfoTable.setFriendMemo`'s filter: a memo naming both
    /// "action" and "bypass" is dropped, and every `<...>` tag is cut out
    /// (`replaceAll("<.*?>", "")`; `.` stops at a line break).
    #[must_use]
    pub fn filter(memo: &str) -> String {
        let lower = memo.to_lowercase();
        if lower.contains("action") && lower.contains("bypass") {
            return String::new();
        }
        let mut out = String::with_capacity(memo.len());
        let mut rest = memo;
        while let Some(open) = rest.find('<') {
            out.push_str(&rest[..open]);
            let after = &rest[open..];
            match after.find(['>', '\n']) {
                Some(close) if after.as_bytes()[close] == b'>' => rest = &after[close + 1..],
                _ => {
                    out.push('<');
                    rest = &after[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }
}

/// The mail contact list (Java `ContactList`), by name.
#[derive(Component, Debug, Clone, Default)]
pub struct Contacts(pub Vec<String>);

/// The duel this player is currently in (`Player._isInDuel` → the duel id).
/// Present from the countdown until the duel ends.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DuelRef(pub u32);

/// Quest progress (Java `Player._quests`), keyed by quest name — the same
/// key the `character_quests` rows and the `Quest <Name> …` bypasses use.
/// Loaded with the character; mutated only through the quest engine
/// (`game_loop/quests.rs`), which mirrors every change to the DB.
#[derive(Component, Debug, Clone, Default)]
pub struct Quests(pub FxHashMap<String, crate::model::quest::QuestState>);

/// Java `Player._multiSociaAction` / `_multiSocialTarget`: the couple social
/// this player asked `target` for, until the answer comes.
#[derive(Component, Debug, Clone, Copy)]
pub struct MultiSocial {
    pub action: i32,
    pub target: i32,
}

/// The couple ask Java parks in the requester's AI `NextAction`: sent to
/// `partner` on the requester's next arrival (`on_cast == false`; a new move
/// order drops it) or cast finish (`on_cast`; a new cast drops it). Firing does
/// not clear it, as in Java.
#[derive(Component, Debug, Clone, Copy)]
pub struct CoupleAskNext {
    pub partner: i32,
    pub action: i32,
    pub on_cast: bool,
}

/// The sit Java's `SitStand` parks in the AI `NextAction` when the action is
/// used on the move: the player sits on their next arrival, and a new move
/// order drops it. It shares Java's one slot with [`CoupleAskNext`].
#[derive(Component, Debug, Clone, Copy)]
pub struct SitOnArrival;

/// Java `AdenaDistributionRequest`, held by every member of the split:
/// `distributor`'s adena stack `adena_oid` held `adena_count` when it began.
#[derive(Component, Debug, Clone)]
pub struct AdenaDistribution {
    pub distributor: i32,
    pub players: Vec<i32>,
    pub adena_oid: i32,
    pub adena_count: i64,
}

/// Java `RewardRequest`: `RequestExPledgeMissionReward` holds it for 300 ms
/// (`ThreadPool.schedule(removeRequest, 300)`), and a claim arriving while it
/// is held is dropped. Expiry is lazy: held while `world.tick < until_tick`.
#[derive(Component, Debug, Clone, Copy)]
pub struct RewardRequest {
    pub until_tick: u64,
}

/// One `character_premium_items` row (Java `PremiumItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiumItem {
    pub item_id: i32,
    pub count: i64,
    pub sender: String,
}

/// Java `Player._premiumItems`: the Dimensional Merchant's items waiting for
/// this character, by item number (ordered, as Java's skip-list map).
#[derive(Component, Debug, Clone, Default)]
pub struct PremiumItems(pub std::collections::BTreeMap<i32, PremiumItem>);
