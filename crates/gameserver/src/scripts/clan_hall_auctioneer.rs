//! The Clan Hall Auctioneer (NPC 30767) — the player side of clan-hall auctions
//! (`ai/others/ClanHallAuctioneer`). A clan leader browses the free halls, reads
//! a hall's auction info, bids on / cancels bids for it, and lists the current
//! bidders; the auction logic lives in [`hall_auction`].
//!
//! The dynamic dist htmls are templated here: the hall list (`%agitList%`), the
//! per-hall info page, the bid form (`%clanAdena%`/`%minBid%`), the bidder list
//! (`%bidderList%`), and the cancel-confirmation. `%auctionEnd%`/`%hours%`/
//! `%minutes%` come from `World.auction_end_tick` (the weekly-close countdown).
//!
//! Refusals and results are system messages with no window, as in Java. Dates
//! are rendered in UTC, the port's stand-in for Java's `ZoneId.systemDefault()`
//! (see `siege::next_siege_millis`).

use crate::data::item_data::ADENA_ID;
use crate::game_loop::clans::hall_auction::{self, BidOutcome, bid_count, highest_bid};
use crate::game_loop::clans::{clan_name_or_empty, clan_of};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::clan::CH_AUCTION;
use crate::model::clan_hall::{ClanHallGrade, ClanHallType};
use crate::network::server_packets::sm_ids;
use crate::world::World;

const AUCTIONEER: i32 = 30767;
const HTML_DIR: &str = "ai/others/ClanHallAuctioneer";
/// Java `PageBuilder.newBuilder(clanHalls, 8, ...)` — halls per list page.
const HALLS_PER_PAGE: usize = 8;
/// Java `PageBuilder.newBuilder(bids, 10, ...)` — bidders per list page.
const BIDDERS_PER_PAGE: usize = 10;

pub struct ClanHallAuctioneer;

impl QuestScript for ClanHallAuctioneer {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanHallAuctioneer"
    }
    fn html_dir(&self) -> &'static str {
        HTML_DIR
    }
    fn start_npcs(&self) -> &[i32] {
        &[AUCTIONEER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[AUCTIONEER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[AUCTIONEER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("ClanHallAuctioneer.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "ClanHallAuctioneer.html" => return Some(event.to_string()),
            "map" => return Some(self.on_map(ctx)),
            "cancelBid" => return self.on_cancel_page(ctx),
            "cancel" => return self.on_cancel(ctx),
            "rebid" => return self.on_rebid(ctx),
            "my_auction" => return self.on_my_auction(ctx),
            _ => {}
        }
        // The dist bid form posts `bid id=%id% bid=' $bidprice '` (quotes and
        // spaces around the value), so parse tolerantly rather than by token.
        let cleaned = event.replace(['\'', '"'], " ");
        let toks: Vec<&str> = cleaned.split_whitespace().collect();
        let hall_id = field(&toks, "id=") as i32;
        let page = field(&toks, "page=") as i32;
        let bid = field(&toks, "bid=");

        if event.starts_with("auctionList") {
            self.on_auction_list(ctx, hall_id, page)
        } else if event.starts_with("bid") {
            self.on_bid(ctx, hall_id, bid)
        } else if event.starts_with("listBidder") {
            if hall_id > 0 {
                render_bidder_list(ctx.world, hall_id, ctx.player, page)
            } else {
                None
            }
        } else {
            // Java: an event it does not know gets no page.
            None
        }
    }
}

impl ClanHallAuctioneer {
    /// `processClanHallBypass`: one hall's info page, or the paged list of
    /// free halls (a system message when there is none).
    fn on_auction_list(&self, ctx: &mut QuestCtx, hall_id: i32, page: i32) -> Option<String> {
        if hall_id > 0 {
            return render_hall_info(ctx.world, hall_id, ctx.player);
        }
        let html = render_hall_list(ctx.world, ctx.player, page);
        if html.is_none() {
            ctx.send_sm(sm_ids::THERE_ARE_NO_CLAN_HALLS_UP_FOR_AUCTION);
        }
        html
    }

    /// `processBidBypass`.
    fn on_bid(&self, ctx: &mut QuestCtx, hall_id: i32, bid: i64) -> Option<String> {
        if hall_id <= 0 || !ctx.world.clan_halls.contains_key(&hall_id) {
            return None;
        }
        let Some(clan_id) = clan_of(ctx.world, ctx.player) else {
            ctx.send_sm(sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_PARTICIPATE_IN_AN_AUCTION);
            return None;
        };
        // Java `!isClanLeader() || clan.getLevel() < 4` — one message for both;
        // the level half is `bidder_refusal`'s first test.
        if !ctx.is_clan_leader() {
            ctx.send_sm(bid_message(BidOutcome::ClanTooLow)?);
            return None;
        }
        if let Some(refusal) = hall_auction::bidder_refusal(ctx.world, hall_id, clan_id) {
            ctx.send_sm(bid_message(refusal)?);
            return None;
        }
        // No amount yet → the templated bid form (clan adena + current minimum).
        if bid == 0 {
            return render_bid_form(ctx.world, clan_id, hall_id, ctx.player);
        }
        // Java sends this first on every bid that carries an amount, before the
        // amount is looked at.
        ctx.send_sm(sm_ids::YOU_HAVE_REGISTERED_FOR_A_CLAN_HALL_AUCTION);
        let now = ctx.world.now_millis();
        let outcome = hall_auction::place_bid(ctx.world, hall_id, clan_id, bid, now);
        ctx.send_sm(bid_message(outcome)?);
        None
    }

    /// The gate `cancelBid`, `cancel` and `my_auction` share in Java: a clan,
    /// its leader, level 4, and a standing bid. Returns `(clan id, hall id)`,
    /// or sends the refusal and returns `None`.
    fn own_auction(&self, ctx: &QuestCtx) -> Option<(i32, i32)> {
        let Some(clan_id) = clan_of(ctx.world, ctx.player) else {
            ctx.send_sm(sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_PARTICIPATE_IN_AN_AUCTION);
            return None;
        };
        if !ctx.is_clan_leader() || ctx.player_clan_level() < hall_auction::MIN_CLAN_LEVEL {
            ctx.send_sm(bid_message(BidOutcome::ClanTooLow)?);
            return None;
        }
        let Some(hall_id) = hall_auction::clan_bid_hall(ctx.world, clan_id) else {
            ctx.send_sm(sm_ids::THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR);
            return None;
        };
        Some((clan_id, hall_id))
    }

    /// The cancel-confirmation page (`cancelBid` verb): shows the clan's own bid
    /// and the non-refundable tax note.
    fn on_cancel_page(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (clan_id, hall_id) = self.own_auction(ctx)?;
        let my_bid = clan_bid(ctx.world, hall_id, clan_id);
        // `%myBidRemain%`: what cancelling pays back (Java writes nine times
        // the bid — see `cancel_refund`).
        Some(
            tpl("ClanHallAuctioneer-cancelBid.html", ctx.world, ctx.player)
                .replace("%myBid%", &my_bid.to_string())
                .replace(
                    "%myBidRemain%",
                    &hall_auction::cancel_refund(my_bid).to_string(),
                ),
        )
    }

    fn on_cancel(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (clan_id, hall_id) = self.own_auction(ctx)?;
        hall_auction::cancel_bid(ctx.world, hall_id, clan_id);
        ctx.send_sm(sm_ids::YOU_HAVE_CANCELED_YOUR_BID);
        None
    }

    /// `rebid`: the raise-my-bid page, for whoever holds the auction right.
    fn on_rebid(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_clan_privilege(CH_AUCTION) {
            ctx.send_sm(
                sm_ids::YOU_MUST_HAVE_RIGHTS_TO_A_CLAN_HALL_AUCTION_IN_ORDER_TO_MAKE_A_BID_FOR_PROVISIONAL_CLAN_HALL,
            );
            return None;
        }
        let clan_id = clan_of(ctx.world, ctx.player)?;
        let hall_id = hall_auction::clan_bid_hall(ctx.world, clan_id)?;
        let world = &*ctx.world;
        Some(
            tpl("ClanHallAuctioneer-bid2.html", world, ctx.player)
                .replace("%id%", &hall_id.to_string())
                .replace("%minBid%", &highest_bid(world, hall_id).to_string())
                .replace("%myBid%", &clan_bid(world, hall_id, clan_id).to_string())
                .replace("%auctionEnd%", &fmt_end(auction_end_millis(world))),
        )
    }

    /// `my_auction`: the hall the clan is bidding on, with its own bid.
    fn on_my_auction(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (clan_id, hall_id) = self.own_auction(ctx)?;
        let world = &*ctx.world;
        let hall = world.clan_halls.get(&hall_id)?;
        let (owner, leader) = owner_names(world, hall.owner_id);
        let (hours, minutes) = auction_remaining(world);
        Some(
            tpl("ClanHallAuctioneer-bidInfo.html", world, ctx.player)
                .replace("%owner%", &owner)
                .replace("%clanLeader%", &leader)
                .replace("%rent%", &hall.lease.to_string())
                .replace("%grade%", &grade_value(hall.grade).to_string())
                .replace("%minBid%", &highest_bid(world, hall_id).to_string())
                .replace("%myBid%", &clan_bid(world, hall_id, clan_id).to_string())
                .replace("%bidNumber%", &bid_count(world, hall_id).to_string())
                .replace("%auctionEnd%", &fmt_end(auction_end_millis(world)))
                .replace("%hours%", &hours.to_string())
                .replace("%minutes%", &minutes.to_string())
                .replace("%id%", &hall_id.to_string()),
        )
    }

    /// `map`: the town's clan-hall map, picked by the NPC's `fnAgitMap`.
    fn on_map(&self, ctx: &mut QuestCtx) -> String {
        let map = ctx
            .npc_param(ctx.npc, "fnAgitMap")
            .unwrap_or_else(|| "gludio".to_string());
        tpl("ClanHallAuctioneer-map.html", ctx.world, ctx.player)
            .replace("%MAP%", &map)
            .replace("%TOWN_NAME%", town_name(&map))
    }
}

/// Java `getTownName`.
fn town_name(map: &str) -> &'static str {
    match map {
        "aden" => "Aden",
        "floran" => "Floran",
        "dion" | "dion01" => "Dion",
        "giran" => "Giran",
        "gludin" => "Gludin",
        "gludio" | "gludio01" => "Gludio",
        "godard" => "Goddard",
        "rune" => "Rune",
        "schuttgart" => "Schuttgart",
        _ => "",
    }
}

/// Java `ClanHallAuction.getClanBid` — what this clan has bid on the hall.
fn clan_bid(world: &World, hall_id: i32, clan_id: i32) -> i64 {
    world
        .clan_hall_bids
        .get(&hall_id)
        .and_then(|b| b.get(&clan_id))
        .map_or(0, |b| b.amount)
}

/// `PageBuilder.build()`'s arithmetic: `(pages, current page, first index)`.
/// A negative page is 0 and one past the end is the last.
fn page_window(len: usize, per_page: usize, page: i32) -> (i32, i32, usize) {
    let pages = len.div_ceil(per_page) as i32;
    let page = page.clamp(0, (pages - 1).max(0));
    (pages, page, page as usize * per_page)
}

/// The list of free auctionable halls (`ClanHallAuctioneer-list.html`), eight to
/// a page, each row linking to its info page and showing the current highest
/// bid. `None` when no hall is free (Java sends a system message instead).
pub(crate) fn render_hall_list(world: &World, viewer_oid: i32, page: i32) -> Option<String> {
    let mut halls: Vec<&crate::model::clan_hall::ClanHall> = world
        .clan_halls
        .values()
        .filter(|h| h.owner_id == 0 && h.hall_type == ClanHallType::Auctionable)
        .collect();
    if halls.is_empty() {
        return None;
    }
    halls.sort_by_key(|h| h.id);
    let (pages, page, start) = page_window(halls.len(), HALLS_PER_PAGE, page);

    let end_date = fmt_day(auction_end_millis(world));
    let mut rows = String::new();
    for h in halls.iter().skip(start).take(HALLS_PER_PAGE) {
        // Java skips a free hall that has no auction (freed since the last
        // Wednesday start) but still counts it in the paging.
        if !hall_auction::has_auction(world, h.id) {
            continue;
        }
        // `&^<id>;` / `&%<id>;` are client-side clan-hall name/desc string refs.
        rows.push_str(&format!(
            "<tr><td width=50><font color=\"aaaaff\">&^{id};</font></td>\
             <td width=100><a action=\"bypass -h Script ClanHallAuctioneer auctionList id={id}\">\
             <font color=\"ffffaa\">&%{id};[0]</font></a></td>\
             <td width=50>{end_date}</td>\
             <td width=70 align=right><font color=\"aaffff\">{bid}</font></td></tr>",
            id = h.id,
            bid = highest_bid(world, h.id),
        ));
    }
    let pager = if pages > 1 {
        crate::game_loop::admin::spawn::next_prev_pager(
            "bypass -h Script ClanHallAuctioneer auctionList",
            page,
            pages,
            " page=",
        )
    } else {
        String::new()
    };
    Some(
        tpl("ClanHallAuctioneer-list.html", world, viewer_oid)
            .replace("%pages%", &pager)
            .replace("%agitList%", &rows),
    )
}

/// One hall's auction info (`ClanHallAuctioneer-info.html`).
pub(crate) fn render_hall_info(world: &World, hall_id: i32, viewer_oid: i32) -> Option<String> {
    let hall = world.clan_halls.get(&hall_id)?;
    // Java dereferences the hall's auction here; a hall without one has no page.
    if !hall_auction::has_auction(world, hall_id) {
        return None;
    }
    let (owner, leader) = owner_names(world, hall.owner_id);
    let (hours, minutes) = auction_remaining(world);
    Some(
        tpl("ClanHallAuctioneer-info.html", world, viewer_oid)
            .replace("%owner%", &owner)
            .replace("%clanLeader%", &leader)
            .replace("%rent%", &hall.lease.to_string())
            .replace("%grade%", &grade_value(hall.grade).to_string())
            .replace("%minBid%", &highest_bid(world, hall_id).to_string())
            .replace("%bidNumber%", &bid_count(world, hall_id).to_string())
            .replace("%auctionEnd%", &fmt_end(auction_end_millis(world)))
            .replace("%hours%", &hours.to_string())
            .replace("%minutes%", &minutes.to_string())
            // Last: `%id%` also appears in the button bypasses and string refs.
            .replace("%id%", &hall_id.to_string()),
    )
}

/// The bid form (`ClanHallAuctioneer-bid1.html`) — the clan's warehouse adena
/// and the current minimum, with the hall id fixed into the confirm bypass.
pub(crate) fn render_bid_form(
    world: &World,
    clan_id: i32,
    hall_id: i32,
    viewer_oid: i32,
) -> Option<String> {
    world.clan_halls.get(&hall_id)?;
    if !hall_auction::has_auction(world, hall_id) {
        return None;
    }
    let adena = world
        .clans
        .get(&clan_id)
        .map(|c| c.warehouse.0.count_of(ADENA_ID))
        .unwrap_or(0);
    Some(
        tpl("ClanHallAuctioneer-bid1.html", world, viewer_oid)
            .replace("%clanAdena%", &adena.to_string())
            .replace("%minBid%", &highest_bid(world, hall_id).to_string())
            .replace("%id%", &hall_id.to_string()),
    )
}

/// The bidder list (`ClanHallAuctioneer-bidderList.html`), newest bid first, ten
/// to a page.
pub(crate) fn render_bidder_list(
    world: &World,
    hall_id: i32,
    viewer_oid: i32,
    page: i32,
) -> Option<String> {
    let bids = world.clan_hall_bids.get(&hall_id)?;
    let mut list: Vec<(i32, &crate::model::clan_hall::ClanHallBid)> =
        bids.iter().map(|(k, v)| (*k, v)).collect();
    // Java sorts by bid time, most recent first.
    list.sort_by_key(|(_, b)| std::cmp::Reverse(b.bid_time));
    let (pages, page, start) = page_window(list.len(), BIDDERS_PER_PAGE, page);

    let mut rows = String::new();
    for (clan_id, b) in list.into_iter().skip(start).take(BIDDERS_PER_PAGE) {
        let name = clan_name_or_empty(world, clan_id);
        rows.push_str(&format!(
            "<tr><td width=100>{name}</td><td width=100>{amount}</td>\
             <td width=70>{time}</td></tr>",
            amount = b.amount,
            time = fmt_date(b.bid_time),
        ));
    }
    // Java hands this pager the hall list's `auctionList` bypass, so its
    // buttons leave the bidder list; they page the bidder list here.
    let pager = if pages > 1 {
        crate::game_loop::admin::spawn::next_prev_pager(
            &format!("bypass -h Script ClanHallAuctioneer listBidder id={hall_id}"),
            page,
            pages,
            " page=",
        )
    } else {
        String::new()
    };
    Some(
        tpl("ClanHallAuctioneer-bidderList.html", world, viewer_oid)
            .replace("%pages%", &pager)
            .replace("%bidderList%", &rows)
            .replace("%id%", &hall_id.to_string()),
    )
}

/// Read one of the auctioneer's html templates.
fn tpl(file: &str, world: &World, viewer_oid: i32) -> String {
    crate::data::htm_cache::read_htm_for(
        world,
        viewer_oid,
        format!("{}data/scripts/{HTML_DIR}/{file}", world.data.root),
    )
    .unwrap_or_default()
}

/// The clan's name and its leader's name for an owner id (`("", "")` if free).
fn owner_names(world: &World, owner_id: i32) -> (String, String) {
    match world.clans.get(&owner_id).filter(|_| owner_id != 0) {
        Some(clan) => (clan.name.clone(), clan.leader_name().to_string()),
        None => (String::new(), String::new()),
    }
}

/// The value after `key` (e.g. `id=`), tolerating the dist templates' quotes and
/// spaces around the number (`bid=' 5000000 '` after quote-stripping becomes
/// `bid=` then a separate `5000000` token).
fn field(toks: &[&str], key: &str) -> i64 {
    for (i, t) in toks.iter().enumerate() {
        if let Some(v) = t.strip_prefix(key) {
            let v = v.trim();
            if !v.is_empty() {
                return v.parse().unwrap_or(0);
            }
            return toks
                .get(i + 1)
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0);
        }
    }
    0
}

/// Epoch-millis the current auction cycle closes (Java `currentTimeMillis() +
/// getRemainingTime()`).
fn auction_end_millis(world: &World) -> i64 {
    world.now_millis() + hall_auction::auction_remaining_millis(world)
}

/// Java `toHours(remaining)` and `toMinutes(remaining % 3600000)`.
fn auction_remaining(world: &World) -> (i64, i64) {
    let ms = hall_auction::auction_remaining_millis(world);
    (ms / 3_600_000, (ms % 3_600_000) / 60_000)
}

/// `dd/MM/yyyy HH:mm` from epoch-millis (Java `Bidder.getFormattedTime`).
fn fmt_date(millis: i64) -> String {
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{day:02}/{month:02}/{year:04} {hour:02}:{minute:02}")
}

/// `dd/MM/yyyy` — the hall list's end-date column.
fn fmt_day(millis: i64) -> String {
    let (year, month, day, _, _, _) = commons::util::civil_from_millis(millis);
    format!("{day:02}/{month:02}/{year:04}")
}

/// `dd/MM/yyyy HH hour mm minutes` — `%auctionEnd%` on the info and bid pages.
fn fmt_end(millis: i64) -> String {
    let (year, month, day, hour, minute, _) = commons::util::civil_from_millis(millis);
    format!("{day:02}/{month:02}/{year:04} {hour:02} hour {minute:02} minutes")
}

fn grade_value(grade: ClanHallGrade) -> i32 {
    match grade {
        ClanHallGrade::None => 0,
        ClanHallGrade::D => 10,
        ClanHallGrade::C => 20,
        ClanHallGrade::B => 30,
        ClanHallGrade::A => 40,
        ClanHallGrade::S => 50,
    }
}

/// The system message Java sends for each `processBidBypass` outcome; `None`
/// where Java says nothing.
fn bid_message(outcome: BidOutcome) -> Option<i16> {
    match outcome {
        BidOutcome::Accepted => Some(sm_ids::YOUR_BID_HAS_BEEN_SUCCESSFULLY_PLACED),
        BidOutcome::HallUnavailable => None,
        BidOutcome::ClanTooLow => Some(
            sm_ids::YOU_CAN_PARTICIPATE_IN_THE_CLAN_HALL_AUCTION_IF_YOUR_CLAN_LEVEL_IS_4_OR_ABOVE_AND_YOU_ARE_THE_CLAN_LEADER_OR_HAVE_THE_AUCTION_RIGHT,
        ),
        BidOutcome::AlreadyOwnsHall => Some(sm_ids::YOU_ALREADY_HAVE_A_CLAN_HALL_SO_YOU_CANNOT_BID),
        BidOutcome::BiddingElsewhere => Some(
            sm_ids::SINCE_YOU_HAVE_ALREADY_SUBMITTED_A_BID_YOU_ARE_NOT_ALLOWED_TO_PARTICIPATE_IN_ANOTHER_AUCTION_AT_THIS_TIME,
        ),
        BidOutcome::BidTooHigh => Some(
            sm_ids::THE_HIGHEST_BID_IS_OVER_999_9_BILLION_THEREFORE_YOU_CANNOT_PLACE_A_BID,
        ),
        BidOutcome::BidTooLow => Some(
            sm_ids::YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE_CURRENTLY_BEING_BID,
        ),
        BidOutcome::NotEnoughAdena => {
            Some(sm_ids::THERE_IS_NOT_ENOUGH_ADENA_IN_THE_CLAN_HALL_WAREHOUSE)
        }
    }
}
