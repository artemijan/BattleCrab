//! Monster Race Track (G26.5) — port of Java `MonsterRace` + the `RaceManager`
//! NPC: the pure race math (per-lane speed roll → winner, pari-mutuel odds), the
//! 1-second race-cycle state machine (board/animation via `MonRaceInfo`), the
//! `mdt_history`/`mdt_bets` persistence, and the `RaceManager` betting dialog
//! (buy a lane ticket, view odds/history, cash a winning ticket out).

use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::time::TICKS_PER_SECOND;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use rustc_hash::FxHashMap;
use std::fmt::Write as _;

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_sm_bare_to_client as send_sm;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::components::player::RaceTicket;
use data::model::components::space::Position;
use data::model::inventory::{Inventory, ItemChange};
use data::model::monster_race::{HistoryInfo, LANES, RaceState};
use data::zone_data::ZoneKind;
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};

/// The Monster Race ticket item (Java 4443) + the eight bet-price tiers.
const RACE_TICKET_ITEM: i32 = 4443;
const TICKET_PRICES: [i64; LANES] = [100, 500, 1000, 5000, 10000, 20000, 50000, 100_000];
/// The racer NPC templates (Java `for i in 31003..31027`).
const FIRST_RACER_TEMPLATE: i32 = 31003;
const LAST_RACER_TEMPLATE: i32 = 31026;
/// `MonRaceInfo` phase codes (Java `CODES`): set up / they're off / mid-race.
const CODE_SETUP: (i32, i32) = (-1, 0);
const CODE_OFF: (i32, i32) = (0, 15322);
const CODE_MID: (i32, i32) = (13765, -1);
/// `SOUND_1` (`PlaySound(1, "S_Race", …)`, the music) and `SOUND_2`.
const RACE_MUSIC: &str = "S_Race";
const RACE_START_SOUND: &str = "ItemSound2.race_start";

/// Roll the eight lanes' 20-step speed tables and decide the placings (Java
/// `MonsterRace.newSpeeds`). Returns `(speeds, first, second)` where `first`/
/// `second` are `(lane, total_speed)` — lane `i + 1` for monster index `i`, as
/// Java's every reader takes it (`getFirstPlace() + 1`, `getMonsters()[lane -
/// 1]`, `getOdds().get(i)`). A tie goes to the later lane. Each step is
/// `Rnd.get(60) + 65` (65..=124), except the final step which is a flat 100.
pub(crate) fn roll_speeds(world: &World) -> ([[i32; 20]; LANES], (i32, i32), (i32, i32)) {
    let mut speeds = [[0i32; 20]; LANES];
    let mut first = (0i32, 0i32);
    let mut second = (0i32, 0i32);
    for (i, lane_speeds) in speeds.iter_mut().enumerate() {
        let mut total = 0;
        for (j, step) in lane_speeds.iter_mut().enumerate() {
            *step = if j == 19 {
                100
            } else {
                world.draw_range(65, 124)
            };
            total += *step;
        }
        let lane = i.to_i32() + 1;
        if total >= first.1 {
            second = first;
            first = (lane, total);
        } else if total >= second.1 {
            second = (lane, total);
        }
    }
    (speeds, first, second)
}

/// Pari-mutuel odds per lane in lane order 1..=8 (Java `calculateOdds`): a lane
/// with no bets pays `0`, else `max(1.25, totalPool * 0.7 / laneBets)`.
///
/// J, fixed: Java lists the odds of the lanes `_betsPerLane` holds a key for,
/// so a lane never bet on (and not in `mdt_bets`) shifts every later lane's
/// odds down one place, and the winner's lookup reads another lane's rate or
/// throws. All eight lanes are listed here.
pub(crate) fn calculate_odds(bets: &FxHashMap<i32, i64>) -> Vec<f64> {
    let total: i64 = (1..=LANES.to_i32())
        .map(|l| bets.get(&l).copied().unwrap_or(0))
        .sum();
    (1..=LANES.to_i32())
        .map(|lane| {
            let amount = bets.get(&lane).copied().unwrap_or(0);
            if amount == 0 {
                0.0
            } else {
                (total.to_f64() * 0.7 / amount.to_f64()).max(1.25)
            }
        })
        .collect()
}

/// Add `amount` to a lane's pooled bet (Java `setBetOnLane`, the in-memory half).
pub(crate) fn add_bet(bets: &mut FxHashMap<i32, i64>, lane: i32, amount: i64) {
    *bets.entry(lane).or_insert(0) += amount;
}

// ---------------------------------------------------------------------------
// The 1-second race cycle (Java `MonsterRace.Announcement`)
// ---------------------------------------------------------------------------

/// Boot restore (Java `MonsterRace` constructor's `loadHistory`/`loadBets`),
/// driven by `DbEvent::MdtLoaded`: seed the history + lane bets, set the race
/// number from the record count, then begin the cycle.
pub(crate) fn on_mdt_loaded(world: &mut World, history: Vec<HistoryInfo>, bets: Vec<(i32, i64)>) {
    world.monster_race.race_number = history.len().to_i32() + 1;
    world.monster_race.history = history;
    world.monster_race.bets = bets.into_iter().collect();
    start(world);
}

/// Begin the perpetual race cycle (Java `scheduleAtFixedRate(new Announcement(),
/// 0, 1000)`). No-op unless `AllowRace`.
pub(crate) fn start(world: &mut World) {
    if !world.cfg.general.allow_race {
        return;
    }
    if world.monster_race.race_number == 0 {
        world.monster_race.race_number = 1;
    }
    schedule_tick(world);
}

fn schedule_tick(world: &mut World) {
    world.scheduler.schedule(
        world.tick + TICKS_PER_SECOND,
        ScheduledTask::MonsterRaceTick,
    );
}

/// One 1-second beat of the race cycle: advance the `countdown` timeline (Java
/// `Announcement.run` on `_finalCountdown`), then re-arm.
pub(crate) fn tick(world: &mut World) {
    if !world.cfg.general.allow_race {
        return;
    }
    if world.monster_race.countdown > 1200 {
        world.monster_race.countdown = 0;
    }
    let n = world.monster_race.race_number;
    match world.monster_race.countdown {
        0 => {
            new_race(world);
            world.monster_race.state = RaceState::AcceptingBets;
            let pkt = race_packet(world, CODE_SETUP);
            broadcast_to_derby(world, &pkt);
            announce(
                world,
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[n],
            );
        }
        c @ (300 | 600 | 840) => {
            let minutes = match c {
                300 => 10,
                600 => 5,
                _ => 1,
            };
            announce(world, sm_ids::NOW_SELLING_TICKETS_FOR_MONSTER_RACE_S1, &[n]);
            announce(
                world,
                sm_ids::TICKET_SALES_FOR_THE_MONSTER_RACE_WILL_END_IN_S1_MIN,
                &[minutes],
            );
        }
        c @ 30..=870 if c % 30 == 0 => {
            announce(
                world,
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[n],
            );
        }
        900 => {
            // Sales close; post the odds.
            world.monster_race.state = RaceState::Waiting;
            world.monster_race.odds = calculate_odds(&world.monster_race.bets);
            announce(
                world,
                sm_ids::TICKETS_ARE_NOW_AVAILABLE_FOR_MONSTER_RACE_S1,
                &[n],
            );
            announce(
                world,
                sm_ids::TICKETS_SALES_ARE_CLOSED_FOR_MONSTER_RACE_S1_ODDS_ARE_POSTED,
                &[n],
            );
        }
        c @ (960 | 1020) => {
            let minutes = if c == 960 { 2 } else { 1 };
            announce(
                world,
                sm_ids::MONSTER_RACE_S2_WILL_BEGIN_IN_S1_MIN,
                &[minutes, n],
            );
        }
        1050 => announce(world, sm_ids::MONSTER_RACE_S1_WILL_BEGIN_IN_30_SEC, &[n]),
        1070 => announce(
            world,
            sm_ids::MONSTER_RACE_S1_IS_ABOUT_TO_BEGIN_COUNTDOWN_IN_FIVE_SEC,
            &[n],
        ),
        c @ 1075..=1079 => announce(world, sm_ids::THE_RACE_WILL_BEGIN_IN_S1_SEC, &[1080 - c]),
        1080 => {
            world.monster_race.state = RaceState::StartingRace;
            announce(world, sm_ids::THEY_RE_OFF, &[]);
            broadcast_to_derby(world, &server_packets::play_music(RACE_MUSIC));
            broadcast_to_derby(world, &server_packets::play_sound(RACE_START_SOUND));
            let pkt = race_packet(world, CODE_OFF);
            broadcast_to_derby(world, &pkt);
        }
        1085 => {
            let pkt = race_packet(world, CODE_MID);
            broadcast_to_derby(world, &pkt);
        }
        1115 => {
            world.monster_race.state = RaceState::RaceEnd;
            finish_race(world);
        }
        1140 => {
            let monsters = world.monster_race.monsters;
            for oid in monsters {
                let pkt = server_packets::delete_object(oid);
                broadcast_to_derby(world, &pkt);
            }
        }
        _ => {}
    }
    world.monster_race.countdown += 1;
    schedule_tick(world);
}

/// Java `newRace` + `newSpeeds`: a fresh history row, eight shuffled racers
/// (packet-only object ids), and the speed roll that fixes the winner.
fn new_race(world: &mut World) {
    let race_number = world.monster_race.race_number;
    world.monster_race.history.push(HistoryInfo {
        race_id: race_number,
        ..Default::default()
    });

    let mut templates: Vec<i32> = (FIRST_RACER_TEMPLATE..=LAST_RACER_TEMPLATE).collect();
    world.draw_shuffle(&mut templates);
    for (lane, &template) in templates.iter().take(LANES).enumerate() {
        let oid = world.next_npc_object_id;
        world.next_npc_object_id += 1;
        world.monster_race.monsters[lane] = oid;
        world.monster_race.monster_templates[lane] = template;
    }

    let (speeds, first, second) = roll_speeds(world);
    world.monster_race.speeds = speeds;
    world.monster_race.first = first;
    world.monster_race.second = second;
}

/// Java's `RACE_END` block: record the placings + winning odds into the current
/// history row, clear the bets, announce the result, advance the race number.
fn finish_race(world: &mut World) {
    let (first_lane, second_lane) = (world.monster_race.first.0, world.monster_race.second.0);
    let odd_rate = world
        .monster_race
        .odds
        .get((first_lane - 1).to_usize())
        .copied()
        .unwrap_or(0.0);
    let race_id = if let Some(h) = world.monster_race.history.last_mut() {
        h.first = first_lane;
        h.second = second_lane;
        h.odd_rate = odd_rate;
        h.race_id
    } else {
        world.monster_race.race_number
    };
    // Persist the result (Java `saveHistory`) and clear the pooled bets in both
    // memory and the DB (Java `clearBets`). Winning tickets pay out later, when
    // their holder cashes them in at the RaceManager (Java `CalculateWin`).
    let _ = world.db.send(DbCommand::SaveMdtHistory {
        race_id,
        first: first_lane,
        second: second_lane,
        odd_rate,
    });
    for v in world.monster_race.bets.values_mut() {
        *v = 0;
    }
    let _ = world.db.send(DbCommand::ClearMdtBets);
    let n = world.monster_race.race_number;
    announce(
        world,
        sm_ids::FIRST_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S1_SECOND_PRIZE_GOES_TO_THE_PLAYER_IN_LANE_S2,
        &[first_lane, second_lane],
    );
    announce(world, sm_ids::MONSTER_RACE_S1_IS_FINISHED, &[n]);
    world.monster_race.race_number += 1;
}

/// Build a `MonRaceInfo` for the current racers with the given phase code.
fn race_packet(world: &World, code: (i32, i32)) -> Vec<u8> {
    let mut monsters = [(0i32, 0i32, 0.0f64, 0.0f64); LANES];
    for (lane, m) in monsters.iter_mut().enumerate() {
        let template = world.monster_race.monster_templates[lane];
        let (display, coll_h, coll_r) = world
            .data
            .npc_data
            .get(template)
            .map_or((template, 0.0, 0.0), |t| {
                (t.display_id, t.collision_height, t.collision_radius)
            });
        *m = (world.monster_race.monsters[lane], display, coll_h, coll_r);
    }
    server_packets::mon_race_info(code.0, code.1, &monsters, &world.monster_race.speeds)
}

/// Send a packet to every player standing in a Derby Track zone (Java
/// `Broadcast.toAllPlayersInZoneType(DerbyTrackZone.class, …)`).
fn broadcast_to_derby(world: &World, pkt: &[u8]) {
    for cs in world.clients.values() {
        let ClientSession::InGame(s) = cs else {
            continue;
        };
        let Some(pos) = world
            .objects
            .get_component::<Position>(&s.player_object_id())
        else {
            continue;
        };
        if world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .any(|z| z.kind == ZoneKind::DerbyTrack)
        {
            cs.send(pkt.to_vec());
        }
    }
}

/// A system message with integer parameters to the Derby Track.
fn announce(world: &World, message: i16, params: &[i32]) {
    let params: Vec<SmParam> = params.iter().map(|&p| SmParam::Int(p)).collect();
    broadcast_to_derby(
        world,
        &server_packets::system_message_with(message, &params),
    );
}
// ---------------------------------------------------------------------------
// The RaceManager NPC dialog (Java `RaceManager.onBypassFeedback`, NPC 30995)
// ---------------------------------------------------------------------------

/// Route a `RaceManager` bypass verb (`BuyTicket`/`ShowOdds`/…) to its handler.
pub(crate) fn race_bypass(
    world: &mut World,
    client_id: u32,
    player: i32,
    npc_oid: i32,
    command: &str,
) {
    // The verbs are `RaceManager.onBypassFeedback`'s: at any other NPC they
    // do nothing (the port let a forged bypass buy a ticket anywhere).
    if !crate::game_loop::npc::is_of_type(world, npc_oid, "RaceManager") {
        return;
    }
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

/// Java `RaceManager` `BuyTicket <val>`: the multi-step lane/price picker, and
/// the final purchase (`val >= 21`) that charges adena, mints ticket 4443, and
/// pools the bet.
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
    let mut val = arg(command);
    // J, fixed: Java stores any `val < 10` as the lane (9, 0 or a negative
    // one mints a ticket on a lane that does not exist) and indexes the price
    // table with `val - 11` up to 19 (an overrun). The port takes lanes 1–8
    // and prices 11–18; anything else starts over.
    if val < 0 || val == 9 || val == 19 {
        val = 0;
    }
    let mut t = ticket(world, player);
    if val == 0 {
        t = [0, 0];
    }
    // Java: a stray "next step" click with the prior step unset restarts;
    // a confirm with only one pick missing falls to the confirm branch's
    // silent return instead (`&&`, both picks empty, restarts).
    if (val == 10 && t[0] == 0) || (val == 20 && t[0] == 0 && t[1] == 0) {
        val = 0;
    }

    if val < 10 {
        // Pick a lane (page 2).
        let mut html = mob_names(page(world, player, npc_oid, 2), world);
        if val == 0 {
            html = html.replace("No1", "");
        } else {
            html = html.replace("No1", &val.to_string());
            t[0] = val;
        }
        set_ticket(world, player, t);
        finalize(world, client_id, npc_oid, &html);
    } else if val < 20 {
        // Pick a price tier (page 3).
        if t[0] == 0 {
            return;
        }
        let mut html = page(world, player, npc_oid, 3)
            .replace("0place", &t[0].to_string())
            .replace("Mob1", &mob_name(world, t[0]));
        if val == 10 {
            html = html.replace("0adena", "");
        } else {
            html = html.replace("0adena", &TICKET_PRICES[(val - 11).to_usize()].to_string());
            t[1] = val - 10;
        }
        set_ticket(world, player, t);
        finalize(world, client_id, npc_oid, &html);
    } else if val == 20 {
        // Confirm page (4).
        if t[0] == 0 || t[1] == 0 {
            return;
        }
        let price = TICKET_PRICES[(t[1] - 1).to_usize()];
        let html = page(world, player, npc_oid, 4)
            .replace("0place", &t[0].to_string())
            .replace("Mob1", &mob_name(world, t[0]))
            .replace("0adena", &price.to_string())
            .replace("0tax", "0")
            .replace("0total", &price.to_string());
        finalize(world, client_id, npc_oid, &html);
    } else {
        // Execute the purchase.
        if t[0] == 0 || t[1] == 0 {
            return;
        }
        let (lane, price) = (t[0], TICKET_PRICES[(t[1] - 1).to_usize()]);
        // `reduceAdena(FEE, price, this, true)`: refused when short, else
        // taken with "$s1 adena disappeared." (the port took it silently).
        if !inventory::reduce_adena(world, client_id, player, price) {
            return;
        }
        set_ticket(world, player, [0, 0]);
        let race_number = world.monster_race.race_number;
        let mut changes: Vec<ItemChange> = Vec::new();
        // Mint the ticket (enchant = race number, custom_type1 = lane,
        // custom_type2 = price / 100).
        if let Some(oids) = inventory::add_inventory_item(world, player, RACE_TICKET_ITEM, 1) {
            let oid = oids[0];
            if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
                inv.set_ticket_fields(oid, lane, race_number, (price / 100).to_i32());
                if let Some(it) = inv.by_object_id(oid) {
                    changes.push(ItemChange::Modified(*it));
                }
            }
        }
        // Pool the bet (memory + DB).
        add_bet(&mut world.monster_race.bets, lane, price);
        let pooled = world.monster_race.bets.get(&lane).copied().unwrap_or(price);
        let _ = world.db.send(DbCommand::SaveMdtBet { lane, bet: pooled });

        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::ACQUIRED_S1_S2,
                &[
                    SmParam::Int(race_number),
                    SmParam::ItemName(RACE_TICKET_ITEM),
                ],
            ),
        );
        inventory::send_inventory_update(world, player, &changes);
        chat0(world, client_id, npc_oid);
    }
}

/// Java `ShowOdds` (page 5): the per-lane odds board (available only once sales
/// have closed).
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
    let mut html = mob_names(page(world, player, npc_oid, 5), world);
    for lane in 1..=LANES.to_i32() {
        let odd = world
            .monster_race
            .odds
            .get((lane - 1).to_usize())
            .copied()
            .unwrap_or(0.0);
        let shown = if odd > 0.0 {
            format!("{odd:.1}")
        } else {
            "&$804;".to_string()
        };
        html = html.replace(&format!("Odd{lane}"), &shown);
    }
    finalize(world, client_id, npc_oid, &html);
}

/// Java `ShowInfo` (page 6): the racer names.
fn show_info(world: &World, client_id: u32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        return;
    }
    let html = mob_names(page_for_client(world, client_id, npc_oid, 6), world);
    finalize(world, client_id, npc_oid, &html);
}

/// Java `ShowTickets` (page 7): the player's past-race tickets as claim links.
fn show_tickets(world: &mut World, client_id: u32, player: i32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        chat0(world, client_id, npc_oid);
        return;
    }
    let race_number = world.monster_race.race_number;
    let mut rows = String::new();
    if let Some(inv) = world.objects.get_component::<Inventory>(&player) {
        for it in inv.items() {
            // ticket: item 4443, enchant = race id; skip the current race.
            if it.item_id == RACE_TICKET_ITEM && it.enchant_level != race_number {
                let _ = write!(
                    rows,
                    "<tr><td><a action=\"bypass -h npc_{npc_oid}_ShowTicket {}\">{} Race Number</a></td><td align=right><font color=\"LEVEL\">{}</font> Number</td><td align=right><font color=\"LEVEL\">{}</font> Adena</td></tr>",
                    it.object_id,
                    it.enchant_level,
                    it.custom_type1,
                    i64::from(it.custom_type2) * 100
                );
            }
        }
    }
    let html = page(world, player, npc_oid, 7).replace("%tickets%", &rows);
    finalize(world, client_id, npc_oid, &html);
}

/// Java `ShowTicket <oid>` (page 8): one past ticket's result + a cash-out link.
fn show_ticket(world: &mut World, client_id: u32, player: i32, npc_oid: i32, command: &str) {
    if !world.cfg.general.allow_race {
        chat0(world, client_id, npc_oid);
        return;
    }
    let oid = arg(command);
    let Some((race_id, lane, bet)) = ticket_fields(world, player, oid)
        .filter(|&(race_id, ..)| race_id != world.monster_race.race_number)
    else {
        // J, fixed: the race still running has a history row with no
        // result yet, so Java shows (and cashes, for 1 %) a live ticket;
        // `ShowTickets` already hides them.
        chat0(world, client_id, npc_oid);
        return;
    };
    let Some(info) = world
        .monster_race
        .history
        .iter()
        .find(|h| h.race_id == race_id)
    else {
        chat0(world, client_id, npc_oid);
        return;
    };
    let odd = if lane == info.first {
        format!("{:.2}", info.odd_rate)
    } else {
        "0.01".to_string()
    };
    let html = page(world, player, npc_oid, 8)
        .replace("%raceId%", &race_id.to_string())
        .replace("%lane%", &lane.to_string())
        .replace("%bet%", &bet.to_string())
        .replace("%firstLane%", &info.first.to_string())
        .replace("%odd%", &odd)
        .replace("%ticketObjectId%", &oid.to_string());
    finalize(world, client_id, npc_oid, &html);
}

/// Java `CalculateWin <oid>`: destroy the ticket and pay its winnings —
/// `bet * (lane == winner ? oddRate : 0.01)` — then `Chat 0` on every path.
fn calculate_win(world: &mut World, client_id: u32, player: i32, npc_oid: i32, command: &str) {
    if world.cfg.general.allow_race {
        cash_ticket(world, client_id, player, arg(command));
    }
    chat0(world, client_id, npc_oid);
}

/// The body of [`calculate_win`]: `destroyItem(FEE, ticket, this, true)`
/// ("$s1 disappeared.") and `addAdena(REWARD, payout, this, true)` ("You have
/// earned $s1 adena.", even for 0, capped at `MaxAdena`). The port sent
/// neither message and showed no page after.
fn cash_ticket(world: &mut World, client_id: u32, player: i32, oid: i32) {
    let Some((race_id, lane, bet)) = ticket_fields(world, player, oid)
        .filter(|&(race_id, ..)| race_id != world.monster_race.race_number)
    else {
        return;
    };
    let Some(info) = world
        .monster_race
        .history
        .iter()
        .find(|h| h.race_id == race_id)
        .copied()
    else {
        return;
    };
    let removed = inventory::remove_inventory_item_change(world, player, oid, 1);
    if removed.is_none() {
        return;
    }
    inventory::send_disappeared(world, client_id, RACE_TICKET_ITEM, 1);
    let payout = (bet.to_f64()
        * if lane == info.first {
            info.odd_rate
        } else {
            0.01
        })
    .to_i64();
    let have = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, data::model::inventory::Inventory::adena);
    let asked = payout;
    let payout = payout.min(world.cfg.character.max_adena - have).max(0);
    if payout > 0 {
        inventory::add_inventory_item(world, player, ADENA_ID, payout);
    }
    // `addAdena(…, sendMessage = true)`: "failed to earn" for a full purse,
    // and the out-of-pocket line once it is full.
    let sm = if payout == 0 && asked > 0 {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_FAILED_TO_EARN_S1_ADENA,
            &[SmParam::Long(asked)],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_EARNED_S1_ADENA,
            &[SmParam::Long(payout)],
        )
    };
    send_to_client(world, client_id, sm);
    if have + payout == world.cfg.character.max_adena {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT,
                &[],
            ),
        );
    }
    let mut changes: Vec<ItemChange> = removed.into_iter().collect();
    if let Some(inv) = world.objects.get_component::<Inventory>(&player)
        && let Some(it) = inv.first_of_item(ADENA_ID)
    {
        changes.push(ItemChange::Modified(*it));
    }
    inventory::send_inventory_update(world, player, &changes);
}

/// Java `ViewHistory` (page 9): the last seven finished races.
fn view_history(world: &mut World, client_id: u32, npc_oid: i32) {
    if !world.cfg.general.allow_race {
        chat0(world, client_id, npc_oid);
        return;
    }
    let mut rows = String::new();
    // Java stores the winners as indexes (0–7) and shows `index + 1`; the
    // port's rows hold lanes (1–8), so a finished race reads the same. The
    // race still running has Java's `0, 0` (shown "1 Lane"), the port's
    // `0, 0` lanes: `max(1)` shows it as Java does without re-meaning the
    // stored `mdt_history` rows.
    for info in world.monster_race.history.iter().rev().take(7) {
        let _ = write!(
            rows,
            "<tr><td><font color=\"LEVEL\">{}</font> th</td><td><font color=\"LEVEL\">{}</font> Lane </td><td><font color=\"LEVEL\">{}</font> Lane</td><td align=right><font color=00ffff>{:.2}</font> Times</td></tr>",
            info.race_id,
            info.first.max(1),
            info.second.max(1),
            info.odd_rate
        );
    }
    let html = page_for_client(world, client_id, npc_oid, 9).replace("%infos%", &rows);
    finalize(world, client_id, npc_oid, &html);
}

// --- dialog helpers ---

/// The trailing integer of a bypass command (e.g. `BuyTicket 12` → 12), 0 if none.
fn arg(command: &str) -> i32 {
    command
        .rsplit(' ')
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(0)
}

fn ticket(world: &World, player: i32) -> [i32; 2] {
    world.comp_or(player, [0, 0], |t: &RaceTicket| t.0)
}

fn set_ticket(world: &mut World, player: i32, values: [i32; 2]) {
    if let Some(t) = world.objects.get_component_mut::<RaceTicket>(&player) {
        t.0 = values;
    } else {
        world.objects.add_components(&player, RaceTicket(values));
    }
}

/// `(race_id, lane, bet)` of a player's ticket item 4443 by object id.
fn ticket_fields(world: &World, player: i32, oid: i32) -> Option<(i32, i32, i64)> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| {
            inv.items()
                .iter()
                .find(|i| i.object_id == oid && i.item_id == RACE_TICKET_ITEM)
                .map(|i| {
                    (
                        i.enchant_level,
                        i.custom_type1,
                        i64::from(i.custom_type2) * 100,
                    )
                })
        })
}

fn mob_name(world: &World, lane: i32) -> String {
    let template = world
        .monster_race
        .monster_templates
        .get((lane - 1).to_usize())
        .copied()
        .unwrap_or(0);
    world
        .data
        .npc_data
        .get(template)
        .map_or_default(|t| t.name.clone())
}

/// Replace `Mob1..Mob8` with the current racers' names.
fn mob_names(mut html: String, world: &World) -> String {
    for lane in 1..=LANES.to_i32() {
        html = html.replace(&format!("Mob{lane}"), &mob_name(world, lane));
    }
    html
}

/// Read a `RaceManager` html page (`data/html/default/<npcId>-<page>.htm`).
/// [`page`] for the handlers that hold only a client id.
fn page_for_client(world: &World, client_id: u32, npc_oid: i32, page_no: i32) -> String {
    page(
        world,
        world.player_oid(client_id).unwrap_or(0),
        npc_oid,
        page_no,
    )
}

fn page(world: &World, viewer_oid: i32, npc_oid: i32, page: i32) -> String {
    let template_id = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map_or(0, |n| n.npc_id);
    crate::game_loop::helpers::read_htm_for(
        world,
        viewer_oid,
        format!(
            "{}data/html/default/{template_id}-{page}.htm",
            world.data.root
        ),
    )
    .unwrap_or_default()
}

fn finalize(world: &World, client_id: u32, npc_oid: i32, html: &str) {
    let content = html
        .replace("1race", &world.monster_race.race_number.to_string())
        .replace("%objectId%", &npc_oid.to_string());
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_oid, &content),
    );
    send_action_failed(world, client_id);
}

/// Java `super.onBypassFeedback(player, "Chat 0")` — fall back to the default page.
fn chat0(world: &mut World, client_id: u32, npc_oid: i32) {
    crate::game_loop::combat::target::npc_chat::show_chat_window(world, client_id, npc_oid, 0);
}
