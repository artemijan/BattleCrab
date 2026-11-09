//! Java `MonsterRaceManager` and the `RaceManager` NPC (30995): the
//! 1-second race cycle at the Monster Race Track (lane speeds, odds, the
//! `MonRaceInfo` board and the derby-zone messages), its `mdt_history` and
//! `mdt_bets` tables, and the betting dialog.
//!
//! Java quirks kept:
//! - the placings are lane indices 0..=7 (stored so in `mdt_history`); the
//!   messages and pages add 1;
//! - `calculateOdds` writes one odd per stored lane in lane order (the
//!   install seeds lanes 1..=8 at 0). The race end reads the winner's odd
//!   by index: with too few lanes it throws before the countdown moves, so
//!   the cycle repeats that second; the odds page throws too and sends
//!   nothing;
//! - the derby broadcast reaches every creature in the zone, and a summon
//!   forwards to its owner wherever the owner stands, so an owner with a
//!   summon on the track gets each packet once more;
//! - Essence has no item 4443: a ticket purchase spends the adena ("You
//!   have spent") and clears the lane and price picked, then `new Item`
//!   throws, so no ticket, no bet, no message and no window follow. The
//!   ticket pages still read the bag for 4443 and find none;
//! - a ticket's race is `getHistory().get(raceId - 1)`: an index, which
//!   throws (nothing sent) past the history;
//! - a bypass number that does not parse throws (nothing sent);
//! - `%.1f` and `%.2f` round half up.

use crate::data::item_data::ADENA_ID;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::time::TICKS_PER_SECOND;
use std::collections::{BTreeMap, HashMap};

use commons::util::rnd;

use crate::data::zone_data::ZoneKind;
use crate::db::DbCommand;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_sm_bare_to_client as send_sm;
use crate::model::components::player::RaceTicket;
use crate::model::components::space::Position;
use crate::model::inventory::Inventory;
use crate::model::monster_race::{HistoryInfo, LANES, RaceState};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// The Monster Race ticket item (Java 4443), absent from Essence's items.
const RACE_TICKET_ITEM: i32 = 4443;
const TICKET_PRICES: [i64; LANES] = [100, 500, 1000, 5000, 10000, 20000, 50000, 100000];
/// The racer NPC templates (Java `for i in 31003..31027`).
const FIRST_RACER_TEMPLATE: i32 = 31003;
const LAST_RACER_TEMPLATE: i32 = 31026;
/// `MonRaceInfo` phase codes (Java `CODES`): set up / they're off / mid-race.
const CODE_SETUP: (i32, i32) = (-1, 0);
const CODE_OFF: (i32, i32) = (0, 15322);
const CODE_MID: (i32, i32) = (13765, -1);

/// Java `newSpeeds`: the eight lanes' 20-step speed tables (each step
/// `Rnd.get(60) + 65`, the last a flat 100) and the first and second place
/// as lane indices. A total equal to the leader's takes the lead.
pub(crate) fn roll_speeds() -> ([[i32; 20]; LANES], usize, usize) {
    let mut speeds = [[0i32; 20]; LANES];
    let (mut first, mut second) = (0usize, 0usize);
    let (mut winner_distance, mut second_distance) = (0, 0);
    for (i, lane_speeds) in speeds.iter_mut().enumerate() {
        let mut total = 0;
        for (j, step) in lane_speeds.iter_mut().enumerate() {
            *step = if j == 19 { 100 } else { rnd::get(60) + 65 };
            total += *step;
        }
        if total >= winner_distance {
            second = first;
            second_distance = winner_distance;
            first = i;
            winner_distance = total;
        } else if total >= second_distance {
            second = i;
            second_distance = total;
        }
    }
    (speeds, first, second)
}

/// Java `calculateOdds`: one odd per stored lane, in lane order; a lane
/// with no bets pays 0, else `max(1.25, total * 0.7 / lane)`.
pub(crate) fn calculate_odds(bets: &HashMap<i32, i64>) -> Vec<f64> {
    let sorted: BTreeMap<i32, i64> = bets.iter().map(|(&k, &v)| (k, v)).collect();
    let total: i64 = sorted.values().sum();
    sorted
        .values()
        .map(|&amount| {
            if amount == 0 {
                0.0
            } else {
                (total as f64 * 0.7 / amount as f64).max(1.25)
            }
        })
        .collect()
}

/// Java `setBetOnLane`'s in-memory half.
pub(crate) fn add_bet(bets: &mut HashMap<i32, i64>, lane: i32, amount: i64) {
    *bets.entry(lane).or_insert(0) += amount;
}

/// Java's `String.format("%.Nf")` for a non-negative value: half up on the
/// double's exact decimal value (`{:.N}` would round a tie to even).
fn format_half_up(value: f64, places: usize) -> String {
    // 60 fractional digits hold the exact expansion of every double this
    // module formats (odds and rates far below 2^53).
    let exact = format!("{:.60}", value.abs());
    let (int_part, frac) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut digits: Vec<u8> = int_part.bytes().chain(frac.bytes().take(places)).collect();
    if frac.as_bytes().get(places).is_some_and(|&d| d >= b'5') {
        // Carry the one up through the kept digits.
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let split = digits.len() - places;
    let text = String::from_utf8(digits).unwrap_or_default();
    if places == 0 {
        text
    } else {
        format!("{}.{}", &text[..split], &text[split..])
    }
}

// ---------------------------------------------------------------------------
// The 1-second race cycle (Java `MonsterRaceManager.Announcement`)
// ---------------------------------------------------------------------------

/// The constructor's `loadHistory`/`loadBets`, from `DbEvent::MdtLoaded`:
/// the race number is one past the history's row count; then the cycle.
pub(crate) fn on_mdt_loaded(world: &mut World, history: Vec<HistoryInfo>, bets: Vec<(i32, i64)>) {
    if !world.cfg.general.allow_race {
        return;
    }
    world.monster_race.race_number = history.len() as i32 + 1;
    world.monster_race.history = history;
    for (lane, bet) in bets {
        add_bet(&mut world.monster_race.bets, lane, bet);
    }
    start(world);
}

/// `scheduleAtFixedRate(new Announcement(), 0, 1000)`, while `AllowRace`.
pub(crate) fn start(world: &mut World) {
    if !world.cfg.general.allow_race {
        return;
    }
    if world.monster_race.race_number == 0 {
        world.monster_race.race_number = 1;
    }
    tick(world);
}

fn schedule_tick(world: &mut World) {
    world.scheduler.schedule(
        world.tick + TICKS_PER_SECOND,
        ScheduledTask::MonsterRaceTick,
    );
}

fn sm(id: i16, params: &[SmParam]) -> Vec<u8> {
    server_packets::system_message_with(id, params)
}

/// One beat of `Announcement.run`, then the next one a second later.
pub(crate) fn tick(world: &mut World) {
    if !world.cfg.general.allow_race {
        return;
    }
    schedule_tick(world);
    if world.monster_race.countdown > 1200 {
        world.monster_race.countdown = 0;
    }
    let n = world.monster_race.race_number;
    match world.monster_race.countdown {
        0 => {
            new_race(world);
            world.monster_race.state = RaceState::AcceptingBets;
            let board = race_packet(world, CODE_SETUP);
            let msg = sm(
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[board, msg]);
        }
        30 | 60 | 90 | 120 | 150 | 180 | 210 | 240 | 270 | 330 | 360 | 390 | 420 | 450 | 480
        | 510 | 540 | 570 | 630 | 660 | 690 | 720 | 750 | 780 | 810 | 870 => {
            let msg = sm(
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[msg]);
        }
        c @ (300 | 600 | 840) => {
            let minutes = match c {
                300 => 10,
                600 => 5,
                _ => 1,
            };
            let msg = sm(
                sm_ids::NOW_SELLING_TICKETS_FOR_MONSTER_RACE_S1,
                &[SmParam::Int(n)],
            );
            // Java's line: the "sales are closed" message with the minutes.
            let msg2 = sm(
                sm_ids::TICKET_SALES_FOR_MONSTER_RACE_S1_ARE_CLOSED,
                &[SmParam::Int(minutes)],
            );
            broadcast_to_derby(world, &[msg, msg2]);
        }
        900 => {
            world.monster_race.state = RaceState::Waiting;
            world.monster_race.odds = calculate_odds(&world.monster_race.bets);
            let msg = sm(
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[SmParam::Int(n)],
            );
            let msg2 = sm(
                sm_ids::TICKETS_SALES_ARE_CLOSED_FOR_MONSTER_RACE_S1_YOU_CAN_SEE_THE_AMOUNT_OF_WIN,
                &[SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[msg, msg2]);
        }
        c @ (960 | 1020) => {
            let minutes = if c == 960 { 2 } else { 1 };
            let msg = sm(
                sm_ids::MONSTER_RACE_S2_WILL_BEGIN_IN_S1_MIN,
                &[SmParam::Int(minutes), SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[msg]);
        }
        1050 => {
            let msg = sm(
                sm_ids::MONSTER_RACE_S1_WILL_BEGIN_IN_30_SEC,
                &[SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[msg]);
        }
        1070 => {
            let msg = sm(
                sm_ids::MONSTER_RACE_S1_IS_ABOUT_TO_BEGIN_COUNTDOWN_IN_5_SEC,
                &[SmParam::Int(n)],
            );
            broadcast_to_derby(world, &[msg]);
        }
        c @ 1075..=1079 => {
            let msg = sm(sm_ids::THE_RACE_BEGINS_IN_S1_SEC, &[SmParam::Int(1080 - c)]);
            broadcast_to_derby(world, &[msg]);
        }
        1080 => {
            world.monster_race.state = RaceState::StartingRace;
            let board = race_packet(world, CODE_OFF);
            broadcast_to_derby(
                world,
                &[
                    sm(sm_ids::THEY_RE_OFF, &[]),
                    server_packets::play_music("S_Race"),
                    server_packets::play_sound("ItemSound2.race_start"),
                    board,
                ],
            );
        }
        1085 => {
            let board = race_packet(world, CODE_MID);
            broadcast_to_derby(world, &[board]);
        }
        1115 => {
            world.monster_race.state = RaceState::RaceEnd;
            if !finish_race(world) {
                // `_odds.get(first)` threw: the countdown stays.
                return;
            }
        }
        1140 => {
            let packets: Vec<Vec<u8>> = world
                .monster_race
                .monsters
                .iter()
                .map(|&oid| server_packets::delete_object(oid))
                .collect();
            broadcast_to_derby(world, &packets);
        }
        _ => {}
    }
    world.monster_race.countdown += 1;
}

/// Java `newRace` + `newSpeeds`: a fresh history row, eight shuffled racers
/// (packet-only object ids), and the speed roll that fixes the placings.
fn new_race(world: &mut World) {
    let race_number = world.monster_race.race_number;
    world.monster_race.history.push(HistoryInfo {
        race_id: race_number,
        ..Default::default()
    });

    let mut templates: Vec<i32> = (FIRST_RACER_TEMPLATE..=LAST_RACER_TEMPLATE).collect();
    rnd::shuffle(&mut templates);
    for (lane, &template) in templates.iter().take(LANES).enumerate() {
        let oid = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        world.monster_race.monsters[lane] = oid;
        world.monster_race.monster_templates[lane] = template;
    }

    let (speeds, first, second) = roll_speeds();
    world.monster_race.speeds = speeds;
    world.monster_race.first = first;
    world.monster_race.second = second;
}

/// The `RACE_END` beat: the placings and the winner's odd into the last
/// history row, saved; the bets cleared; the result told; the race number
/// moved on. `false` when the odd is missing (Java throws after the
/// placings are set).
fn finish_race(world: &mut World) -> bool {
    let (first, second) = (world.monster_race.first, world.monster_race.second);
    let Some(last) = world.monster_race.history.last_mut() else {
        return false;
    };
    last.first = first as i32;
    last.second = second as i32;
    let Some(&odd_rate) = world.monster_race.odds.get(first) else {
        return false;
    };
    last.odd_rate = odd_rate;
    let info = *last;
    let _ = world.db.send(DbCommand::SaveMdtHistory {
        race_id: info.race_id,
        first: info.first,
        second: info.second,
        odd_rate: info.odd_rate,
    });
    for v in world.monster_race.bets.values_mut() {
        *v = 0;
    }
    let _ = world.db.send(DbCommand::ClearMdtBets);
    let n = world.monster_race.race_number;
    let msg = sm(
        sm_ids::FIRST_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S1_SECOND_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S2,
        &[SmParam::Int(first as i32 + 1), SmParam::Int(second as i32 + 1)],
    );
    let msg2 = sm(sm_ids::MONSTER_RACE_S1_IS_FINISHED, &[SmParam::Int(n)]);
    broadcast_to_derby(world, &[msg, msg2]);
    world.monster_race.race_number += 1;
    true
}

/// A `MonRaceInfo` for the current racers with the given phase code.
fn race_packet(world: &World, code: (i32, i32)) -> Vec<u8> {
    let mut monsters = [(0i32, 0i32, 0.0f64, 0.0f64); LANES];
    for (lane, m) in monsters.iter_mut().enumerate() {
        let template = world.monster_race.monster_templates[lane];
        let (display, coll_h, coll_r) = world
            .data
            .npc_data
            .get(template)
            .map(|t| (t.display_id, t.collision_height, t.collision_radius))
            .unwrap_or((template, 0.0, 0.0));
        *m = (world.monster_race.monsters[lane], display, coll_h, coll_r);
    }
    server_packets::mon_race_info(code.0, code.1, &monsters, &world.monster_race.speeds)
}

fn in_derby(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Position>(&oid)
        .is_some_and(|pos| {
            world
                .data
                .zone_data
                .zones_at(pos.x, pos.y, pos.z)
                .any(|z| z.kind == ZoneKind::DerbyTrack)
        })
}

/// The manager's `broadcastToAllPlayersInDerbyZone`: every creature in a
/// derby zone is sent the packets; a player gets them for itself and once
/// more for each of its summons there (`Summon.sendPacket` forwards).
fn broadcast_to_derby(world: &World, packets: &[Vec<u8>]) {
    for player in world.in_game_player_oids().collect::<Vec<_>>() {
        let summons = [
            crate::game_loop::servitor::pet::pet_of(world, player),
            crate::game_loop::servitor::servitor_of(world, player),
        ];
        let times = usize::from(in_derby(world, player))
            + summons
                .iter()
                .flatten()
                .filter(|&&s| in_derby(world, s))
                .count();
        let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player) else {
            continue;
        };
        for _ in 0..times {
            for packet in packets {
                send_to_client(world, client_id, packet.clone());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The RaceManager NPC dialog (Java `RaceManager.onBypassFeedback`, NPC 30995)
// ---------------------------------------------------------------------------

/// Route a RaceManager bypass verb to its handler.
pub(crate) fn race_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) {
    match command.split(' ').next().unwrap_or("") {
        "BuyTicket" => buy_ticket(world, client_id, player, npc_oid, command),
        "ShowOdds" => show_odds(world, client_id, player, npc_oid),
        "ShowInfo" => show_info(world, client_id, npc_oid),
        "ShowTickets" => show_tickets(world, client_id, player, npc_oid),
        "ShowTicket" => show_ticket(world, client_id, player, npc_oid, command),
        "CalculateWin" => calculate_win(world, client_id, player, npc_oid, command),
        "ViewHistory" => view_history(world, client_id, npc_oid),
        _ => {}
    }
}

/// `Integer.parseInt(command.substring(skip))`; `None` where Java throws.
fn number_after(command: &str, skip: usize) -> Option<i32> {
    command.get(skip..)?.parse().ok()
}

/// `BuyTicket <val>`: the lane and price pages, the confirm page, and the
/// purchase (`val > 20`).
fn buy_ticket(world: &mut World, client_id: u32, player: i32, npc_oid: i32, command: &str) {
    if !world.cfg.general.allow_race || world.monster_race.state != RaceState::AcceptingBets {
        send_sm(
            world,
            client_id,
            sm_ids::MONSTER_RACE_TICKETS_ARE_NO_LONGER_AVAILABLE,
        );
        chat0(world, client_id, npc_oid);
        return;
    }
    let Some(mut val) = number_after(command, 10) else {
        return;
    };
    let mut t = ticket(world, player);
    if val == 0 {
        t = [0, 0];
        set_ticket(world, player, t);
    }
    if (val == 10 && t[0] == 0) || (val == 20 && t[0] == 0 && t[1] == 0) {
        val = 0;
    }

    let html = if val < 10 {
        let mut html = mob_names(page(world, player, npc_oid, 2), world);
        if val == 0 {
            html = html.replace("No1", "");
        } else {
            html = html.replace("No1", &val.to_string());
            t[0] = val;
            set_ticket(world, player, t);
        }
        html
    } else if val < 20 {
        if t[0] == 0 {
            return;
        }
        let Some(name) = mob_name(world, t[0]) else {
            return;
        };
        let mut html = page(world, player, npc_oid, 3)
            .replace("0place", &t[0].to_string())
            .replace("Mob1", &name);
        if val == 10 {
            html = html.replace("0adena", "");
        } else {
            let Some(price) = TICKET_PRICES.get((val - 11) as usize) else {
                return;
            };
            html = html.replace("0adena", &price.to_string());
            t[1] = val - 10;
            set_ticket(world, player, t);
        }
        html
    } else if val == 20 {
        if t[0] == 0 || t[1] == 0 {
            return;
        }
        let Some(name) = mob_name(world, t[0]) else {
            return;
        };
        let price = TICKET_PRICES[(t[1] - 1) as usize];
        page(world, player, npc_oid, 4)
            .replace("0place", &t[0].to_string())
            .replace("Mob1", &name)
            .replace("0adena", &price.to_string())
            .replace("0tax", "0")
            .replace("0total", &price.to_string())
    } else {
        if t[0] == 0 || t[1] == 0 {
            return;
        }
        let price = TICKET_PRICES[(t[1] - 1) as usize];
        if !inventory::destroy_item_by_item_id(world, client_id, player, ADENA_ID, price, true) {
            return;
        }
        set_ticket(world, player, [0, 0]);
        // `new Item(id, 4443)`: Essence has no such item, so the
        // constructor throws here and the purchase stops.
        if world.data.item_data.get(RACE_TICKET_ITEM).is_none() {
            return;
        }
        mint_ticket(world, client_id, player, t[0], price);
        chat0(world, client_id, npc_oid);
        return;
    };
    let html = html.replace("1race", &world.monster_race.race_number.to_string());
    finalize(world, client_id, npc_oid, html);
}

/// The rest of the purchase, for an item table that has the ticket: the
/// ticket (enchant = race, type1 = lane, type2 = price / 100) without a
/// message, "You have obtained +race ticket", and the lane's pooled bet.
fn mint_ticket(world: &mut World, client_id: u32, player: i32, lane: i32, price: i64) {
    let race_number = world.monster_race.race_number;
    let Some(added) = inventory::add_inventory_item_tracked(world, player, RACE_TICKET_ITEM, 1)
    else {
        return;
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        for &(oid, _) in &added {
            inv.set_ticket_fields(oid, lane, race_number, (price / 100) as i32);
        }
    }
    let changes = inventory::added_changes(world, player, &added);
    inventory::send_inventory_update(world, player, changes);
    send_to_client(
        world,
        client_id,
        sm(
            sm_ids::YOU_HAVE_OBTAINED_S1_S2_2,
            &[
                SmParam::Int(race_number),
                SmParam::ItemName(RACE_TICKET_ITEM),
            ],
        ),
    );
    add_bet(&mut world.monster_race.bets, lane, price);
    let pooled = world.monster_race.bets[&lane];
    let _ = world.db.send(DbCommand::SaveMdtBet { lane, bet: pooled });
}

/// `ShowOdds` (page 5), once sales have closed.
fn show_odds(world: &mut World, client_id: u32, player: i32, npc_oid: i32) {
    if !world.cfg.general.allow_race || world.monster_race.state == RaceState::AcceptingBets {
        send_sm(
            world,
            client_id,
            sm_ids::MONSTER_RACE_PAYOUT_INFORMATION_IS_NOT_AVAILABLE_WHILE_TICKETS_ARE_BEING_SOLD,
        );
        chat0(world, client_id, npc_oid);
        return;
    }
    if world.monster_race.odds.len() < LANES {
        // `getOdds().get(i)` throws.
        return;
    }
    let mut html = page(world, player, npc_oid, 5);
    for i in 0..LANES {
        let n = i + 1;
        html = html.replace(
            &format!("Mob{n}"),
            &mob_name(world, n as i32).unwrap_or_default(),
        );
        let odd = world.monster_race.odds[i];
        let shown = if odd > 0.0 {
            format_half_up(odd, 1)
        } else {
            "&$804;".to_string()
        };
        html = html.replace(&format!("Odd{n}"), &shown);
    }
    let html = html.replace("1race", &world.monster_race.race_number.to_string());
    finalize(world, client_id, npc_oid, html);
}

/// `ShowInfo` (page 6): the racer names.
fn show_info(world: &World, client_id: u32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        return;
    }
    let html = mob_names(page_for_client(world, client_id, npc_oid, 6), world);
    finalize(world, client_id, npc_oid, html);
}

/// `ShowTickets` (page 7): the player's tickets of past races.
fn show_tickets(world: &mut World, client_id: u32, player: i32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        chat0(world, client_id, npc_oid);
        return;
    }
    let race_number = world.monster_race.race_number;
    let mut rows = String::new();
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        for it in inv.items() {
            if it.item_id == RACE_TICKET_ITEM && it.enchant_level != race_number {
                rows.push_str(&format!(
                    "<tr><td><a action=\"bypass -h npc_%objectId%_ShowTicket {}\">{} Race Number</a></td><td align=right><font color=\"LEVEL\">{}</font> Number</td><td align=right><font color=\"LEVEL\">{}</font> Adena</td></tr>",
                    it.object_id, it.enchant_level, it.custom_type1, it.custom_type2 * 100
                ));
            }
        }
    }
    let html = page(world, player, npc_oid, 7).replace("%tickets%", &rows);
    finalize(world, client_id, npc_oid, html);
}

/// The ticket by object id and its race's history row
/// (`getHistory().get(raceId - 1)`): `Err(true)` sends "Chat 0" (no ticket),
/// `Err(false)` nothing (Java throws).
fn ticket_and_race(
    world: &World,
    player: i32,
    oid: i32,
) -> Result<(i32, i32, i64, HistoryInfo), bool> {
    let (race_id, lane, bet) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(oid))
        .map(|i| {
            (
                i.enchant_level,
                i.custom_type1,
                i64::from(i.custom_type2) * 100,
            )
        })
        .ok_or(true)?;
    let info = usize::try_from(race_id - 1)
        .ok()
        .and_then(|i| world.monster_race.history.get(i))
        .copied()
        .ok_or(false)?;
    Ok((race_id, lane, bet, info))
}

/// `ShowTicket <oid>` (page 8): one ticket's result and its cash-out link.
fn show_ticket(world: &mut World, client_id: u32, player: i32, npc_oid: i32, command: &str) {
    let Some(oid) = number_after(command, 11) else {
        return;
    };
    if !world.cfg.general.allow_race || oid == 0 {
        chat0(world, client_id, npc_oid);
        return;
    }
    let (race_id, lane, bet, info) = match ticket_and_race(world, player, oid) {
        Ok(found) => found,
        Err(true) => {
            chat0(world, client_id, npc_oid);
            return;
        }
        Err(false) => return,
    };
    let odd = if lane == info.first + 1 {
        format_half_up(info.odd_rate, 2)
    } else {
        "0.01".to_string()
    };
    let html = page(world, player, npc_oid, 8)
        .replace("%raceId%", &race_id.to_string())
        .replace("%lane%", &lane.to_string())
        .replace("%bet%", &bet.to_string())
        .replace("%firstLane%", &(info.first + 1).to_string())
        .replace("%odd%", &odd);
    let html = html
        .replace("%objectId%", &npc_oid.to_string())
        .replace("%ticketObjectId%", &oid.to_string());
    send_page(world, client_id, npc_oid, &html);
}

/// `CalculateWin <oid>`: the ticket destroyed, then
/// `bet * (winner ? oddRate : 0.01)` adena (cut to an int), then "Chat 0".
fn calculate_win(world: &mut World, client_id: u32, player: i32, npc_oid: i32, command: &str) {
    let Some(oid) = number_after(command, 13) else {
        return;
    };
    if !world.cfg.general.allow_race || oid == 0 {
        chat0(world, client_id, npc_oid);
        return;
    }
    let (_, lane, bet, info) = match ticket_and_race(world, player, oid) {
        Ok(found) => found,
        Err(true) => {
            chat0(world, client_id, npc_oid);
            return;
        }
        Err(false) => return,
    };
    let held = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(oid))
        .map_or(0, |i| i.count);
    if inventory::destroy_item_with_message(world, client_id, player, oid, held).is_some() {
        let rate = if lane == info.first + 1 {
            info.odd_rate
        } else {
            0.01
        };
        add_adena(
            world,
            client_id,
            player,
            i64::from((bet as f64 * rate) as i32),
        );
    }
    chat0(world, client_id, npc_oid);
}

/// `Player.addAdena(…, sendMessage = true)`.
fn add_adena(world: &mut World, client_id: u32, player: i32, count: i64) {
    let held = inventory::adena(world, player);
    let room = world.cfg.character.max_adena - held;
    let count_capped = count.min(room);
    if count_capped == 0 && count > 0 {
        send_to_client(
            world,
            client_id,
            sm(
                sm_ids::YOU_HAVE_FAILED_TO_ACQUIRE_S1_ADENA,
                &[SmParam::Long(count)],
            ),
        );
    } else {
        send_to_client(
            world,
            client_id,
            sm(
                sm_ids::YOU_HAVE_OBTAINED_S1_ADENA_2,
                &[SmParam::Long(count_capped)],
            ),
        );
    }
    if count_capped > 0
        && let Some(changes) =
            inventory::add_inventory_item_changes(world, player, ADENA_ID, count_capped)
    {
        inventory::send_inventory_update(world, player, changes);
    }
}

/// `ViewHistory` (page 9): the last seven races, newest first.
fn view_history(world: &mut World, client_id: u32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        chat0(world, client_id, npc_oid);
        return;
    }
    let mut rows = String::new();
    for info in world.monster_race.history.iter().rev().take(7) {
        rows.push_str(&format!(
            "<tr><td><font color=\"LEVEL\">{}</font> th</td><td><font color=\"LEVEL\">{}</font> Lane </td><td><font color=\"LEVEL\">{}</font> Lane</td><td align=right><font color=00ffff>{}</font> Times</td></tr>",
            info.race_id,
            info.first + 1,
            info.second + 1,
            format_half_up(info.odd_rate, 2)
        ));
    }
    let html = page_for_client(world, client_id, npc_oid, 9).replace("%infos%", &rows);
    finalize(world, client_id, npc_oid, html);
}

// --- dialog helpers ---

fn ticket(world: &World, player: i32) -> [i32; 2] {
    world
        .objects
        .get_component::<RaceTicket>(&player)
        .map_or([0, 0], |t| t.0)
}

fn set_ticket(world: &mut World, player: i32, values: [i32; 2]) {
    if let Some(t) = world.objects.get_component_mut::<RaceTicket>(&player) {
        t.0 = values;
    } else {
        world.objects.add_components(&player, RaceTicket(values));
    }
}

/// The racer on `lane` (1..=8); `None` off the track (Java's array index
/// throws).
fn mob_name(world: &World, lane: i32) -> Option<String> {
    let template = *world
        .monster_race
        .monster_templates
        .get(usize::try_from(lane - 1).ok()?)?;
    Some(
        world
            .data
            .npc_data
            .get(template)
            .map(|t| t.name.clone())
            .unwrap_or_default(),
    )
}

/// `Mob1..Mob8` replaced with the current racers' names.
fn mob_names(mut html: String, world: &World) -> String {
    for lane in 1..=LANES as i32 {
        html = html.replace(
            &format!("Mob{lane}"),
            &mob_name(world, lane).unwrap_or_default(),
        );
    }
    html
}

/// [`page`] for the handlers that hold only a client id.
fn page_for_client(world: &World, client_id: u32, npc_oid: i32, page_no: i32) -> String {
    page(
        world,
        world.player_oid(client_id).unwrap_or(0),
        npc_oid,
        page_no,
    )
}

/// `getHtmlPath(npcId, page)`: `data/html/default/<npcId>-<page>.htm`.
fn page(world: &World, viewer_oid: i32, npc_oid: i32, page: i32) -> String {
    let npc_id = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .map_or(0, |n| n.npc_id);
    crate::data::htm_cache::read_htm_for(
        world,
        viewer_oid,
        format!("{}data/html/default/{npc_id}-{page}.htm", world.data.root),
    )
    .unwrap_or_default()
}

/// `%objectId%`, then the page and an `ActionFailed`.
fn finalize(world: &World, client_id: u32, npc_oid: i32, html: String) {
    let content = html.replace("%objectId%", &npc_oid.to_string());
    send_page(world, client_id, npc_oid, &content);
}

fn send_page(world: &World, client_id: u32, npc_oid: i32, html: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, html),
    );
    send_action_failed(world, client_id);
}

/// `super.onBypassFeedback(player, "Chat 0")`: the default page.
fn chat0(world: &mut World, client_id: u32, npc_oid: i32) {
    crate::game_loop::combat::target::show_chat_window(world, client_id, npc_oid, 0);
}

#[cfg(test)]
mod tests {
    use super::format_half_up;

    /// Java's `%.Nf` rounds a tie up: the 1.25 floor shows as 1.3.
    #[test]
    fn java_format_rounds_half_up() {
        assert_eq!(format_half_up(1.25, 1), "1.3");
        assert_eq!(format_half_up(2.8, 1), "2.8");
        assert_eq!(format_half_up(0.125, 2), "0.13");
        assert_eq!(format_half_up(2.0, 2), "2.00");
        // 0.15 is stored just under the tie, so it rounds down.
        assert_eq!(format_half_up(0.15, 1), "0.1");
    }
}
