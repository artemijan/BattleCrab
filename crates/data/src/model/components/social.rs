use bevy_ecs::component::Component;
use rustc_hash::FxHashMap;

/// Back-pointer only: the party's member list decides membership.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyRef(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    PartyInvite { party_id: u32 },
    ClanInvite { clan_id: i32, pledge_type: i32 },
    AllyInvite { ally_id: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionKind {
    Trade,
    Friend,
    Duel,
    PartyDuel,
    CommandChannel,
    PartyRoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveRequest {
    pub requester: i32,
    pub kind: TransactionKind,
}

/// Display mirror for `UserInfo`/`CharInfo`: `World.matching_rooms` is the
/// authority, and only `game_loop::party::rooms` writes this.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InMatchingRoom;

/// Party invites only, on both sides while in flight; clan and alliance invites
/// use [`PendingPartnerRequest`], the other requests [`ActiveRequest`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRequest {
    pub kind: RequestKind,
    pub other: i32,
    pub answerer: bool,
    pub seq: u64,
}

/// A slot apart from the party one, so a pending party invite does not block a
/// clan invite, nor the reverse.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingPartnerRequest(pub PendingRequest);

#[derive(Component, Debug, Clone, Default)]
pub struct Friends(pub Vec<crate::model::char_data::FriendInfo>);

/// A character below `MinimumChatLevel` may still answer these.
#[derive(Component, Debug, Clone, Default)]
pub struct Whisperers(pub rustc_hash::FxHashSet<i32>);

#[derive(Component, Debug, Clone, Default)]
pub struct FriendMemos(pub FxHashMap<i32, String>);

impl FriendMemos {
    #[must_use]
    pub fn of(&self, other: i32) -> String {
        self.0.get(&other).cloned().unwrap_or_default()
    }

    /// Drops a memo that names both "action" and "bypass", and cuts out every
    /// `<...>` tag.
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

#[derive(Component, Debug, Clone, Default)]
pub struct Contacts(pub Vec<String>);

#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DuelRef(pub u32);

/// Change only through `game_loop/quests.rs`, which mirrors every change to the
/// DB.
#[derive(Component, Debug, Clone, Default)]
pub struct Quests(pub FxHashMap<String, crate::model::quest::QuestState>);

#[derive(Component, Debug, Clone, Copy)]
pub struct MultiSocial {
    pub action: i32,
    pub target: i32,
}

/// Sent on the requester's next arrival, or with `on_cast` on the next cast
/// finish; a new move order or cast drops it. Sending does not clear it.
#[derive(Component, Debug, Clone, Copy)]
pub struct CoupleAskNext {
    pub partner: i32,
    pub action: i32,
    pub on_cast: bool,
}

/// A new move order drops it. Only one of this and [`CoupleAskNext`] can be
/// pending.
#[derive(Component, Debug, Clone, Copy)]
pub struct SitOnArrival;

#[derive(Component, Debug, Clone)]
pub struct AdenaDistribution {
    pub distributor: i32,
    pub players: Vec<i32>,
    pub adena_oid: i32,
    pub adena_count: i64,
}

/// A reward claim that arrives while `world.tick < until_tick` is dropped.
#[derive(Component, Debug, Clone, Copy)]
pub struct RewardRequest {
    pub until_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiumItem {
    pub item_id: i32,
    pub count: i64,
    pub sender: String,
}

#[derive(Component, Debug, Clone, Default)]
pub struct PremiumItems(pub std::collections::BTreeMap<i32, PremiumItem>);
