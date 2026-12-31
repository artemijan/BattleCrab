use rustc_hash::FxHashMap;

use enum_ordinalize::Ordinalize;

const MILLIS_PER_MINUTE: i64 = 60_000;
const MILLIS_PER_HOUR: i64 = 3_600_000;
const MILLIS_PER_DAY: i64 = 86_400_000;
const MILLIS_PER_WEEK: i64 = 7 * MILLIS_PER_DAY;

/// The ordinal is stored in `item_auction.auctionStateId`: do not reorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i8)]
#[ordinalize(ordinal(pub const fn state_id, doc = "Java `ordinal()` — the persisted `item_auction.auctionStateId` byte."))]
#[ordinalize(from_ordinal(pub const fn from_state_id, doc = "Inverse of [`AuctionState::state_id`] — `None` on an out-of-range byte."))]
pub enum AuctionState {
    Created = 0,
    Started = 1,
    Finished = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtendState {
    #[default]
    Initial,
    ExtendBy5Min,
    ExtendBy3Min,
    ExtendByConfigPhaseA,
    ExtendByConfigPhaseB,
}

#[derive(Debug, Clone, Copy)]
pub struct ItemAuctionBid {
    pub player_obj_id: i32,
    pub last_bid: i64,
}

impl ItemAuctionBid {
    #[must_use]
    pub fn is_canceled(&self) -> bool {
        self.last_bid <= 0
    }
}

#[derive(Debug, Clone)]
pub struct ItemAuction {
    pub auction_id: i32,
    pub instance_id: i32,
    pub auction_item_id: i32,
    pub starting_time: i64,
    pub ending_time: i64,
    pub state: AuctionState,
    pub extend_state: ExtendState,
    pub scheduled_extend_state: ExtendState,
    pub bids: Vec<ItemAuctionBid>,
    pub last_bid_player: i32,
    /// Moved only by [`Self::note_bid`], so an equal bid leaves the earlier
    /// bidder in front.
    pub highest_bidder: Option<i32>,
}

impl ItemAuction {
    #[must_use]
    pub fn new(
        auction_id: i32,
        instance_id: i32,
        auction_item_id: i32,
        starting_time: i64,
        ending_time: i64,
        state: AuctionState,
    ) -> Self {
        Self {
            auction_id,
            instance_id,
            auction_item_id,
            starting_time,
            ending_time,
            state,
            extend_state: ExtendState::Initial,
            scheduled_extend_state: ExtendState::Initial,
            bids: Vec::new(),
            last_bid_player: 0,
            highest_bidder: None,
        }
    }

    #[must_use]
    pub fn highest_bid(&self) -> Option<&ItemAuctionBid> {
        self.highest_bidder
            .and_then(|p| self.bid_of(p))
            .filter(|b| !b.is_canceled())
    }

    pub fn note_bid(&mut self, player_obj_id: i32) {
        let Some(bid) = self.bid_of(player_obj_id).map(|b| b.last_bid) else {
            return;
        };
        if self.highest_bid().is_none_or(|h| h.last_bid < bid) {
            self.highest_bidder = Some(player_obj_id);
        }
    }

    #[must_use]
    pub fn bid_of(&self, player_obj_id: i32) -> Option<&ItemAuctionBid> {
        self.bids.iter().find(|b| b.player_obj_id == player_obj_id)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct InstanceRuntime {
    pub current: Option<i32>,
    pub next: Option<i32>,
}

#[derive(Debug, Default)]
pub struct ItemAuctionManager {
    pub enabled: bool,
    pub next_auction_id: i32,
    pub auctions: FxHashMap<i32, ItemAuction>,
    pub instances: FxHashMap<i32, InstanceRuntime>,
}

impl ItemAuctionManager {
    pub fn alloc_auction_id(&mut self) -> i32 {
        super::alloc_id(&mut self.next_auction_id)
    }

    pub fn auctions_for(&self, instance_id: i32) -> impl Iterator<Item = &ItemAuction> {
        self.auctions
            .values()
            .filter(move |a| a.instance_id == instance_id)
    }
}

/// At or after `now_millis`, in UTC. `weekday` is `Mon=0..=Sun=6`; exactly one
/// of `weekday` and `interval_days` is set.
#[must_use]
pub fn next_date(
    now_millis: i64,
    weekday: Option<u32>,
    interval_days: Option<i32>,
    hour: u32,
    minute: u32,
) -> i64 {
    let now_day = now_millis.div_euclid(MILLIS_PER_DAY);
    let time_of_day = i64::from(hour) * MILLIS_PER_HOUR + i64::from(minute) * MILLIS_PER_MINUTE;
    if let Some(target) = weekday {
        let now_weekday = (now_day + 3).rem_euclid(7);
        let delta = i64::from(target) - now_weekday;
        let candidate = (now_day + delta) * MILLIS_PER_DAY + time_of_day;
        calc_dest_time(candidate, now_millis, MILLIS_PER_WEEK)
    } else {
        let interval = i64::from(interval_days.unwrap_or(1).max(1)) * MILLIS_PER_DAY;
        let candidate = now_day * MILLIS_PER_DAY + time_of_day;
        calc_dest_time(candidate, now_millis, interval)
    }
}

fn calc_dest_time(time: i64, date: i64, add: i64) -> i64 {
    let mut time = time;
    if time < date {
        time += ((date - time) / add) * add;
        if time < date {
            time += add;
        }
    }
    time
}
