//! `OlympiadGameNormal.validateWinner`: who won a bout, and what it costs and
//! pays.

use super::matches::is_online;
use super::stadium;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::olympiad::{CompetitionType, FightRecord, NobleStats, OlympiadMatch};
use db::DbCommand;
use network::server_packets as sp;
use network::server_packets::{SmParam, sm_ids};

/// How a bout ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Never began: the sides that were not fit to fight.
    Default([bool; 2]),
    /// The winner's index; the other side left the world.
    Crash(usize),
    BothCrashed,
    Win(usize),
    Tie,
}

/// Settle the bout of `arena`: points, records, rewards, the result window,
/// the listeners and the fight history.
pub(super) fn validate_winner(world: &mut World, arena: usize) {
    let Some(m) = world.olympiad.match_in(arena).cloned() else {
        return;
    };
    let verdict = verdict(world, &m);
    let points = [points_of(world, &m, 0), points_of(world, &m, 1)];
    let divider = match m.kind {
        CompetitionType::Classed => world.cfg.olympiad.divider_classed,
        CompetitionType::NonClassed => world.cfg.olympiad.divider_nonclassed,
    }
    .max(1);
    let max_points = world.cfg.olympiad.max_points;
    let stake = (points[0].min(points[1]) / divider).clamp(1, max_points);
    record(world, &m, verdict, stake);

    // What each side's points change by; `None` keeps it out of the result.
    let change: [Option<i32>; 2] = match verdict {
        Verdict::Default(unfit) => {
            std::array::from_fn(|i| unfit[i].then(|| -(points[i] / 3).min(max_points)))
        }
        Verdict::Crash(winner) | Verdict::Win(winner) => {
            std::array::from_fn(|i| Some(if i == winner { stake } else { -stake }))
        }
        Verdict::BothCrashed => [Some(-stake); 2],
        Verdict::Tie => std::array::from_fn(|i| Some(-(points[i] / divider).min(max_points))),
    };

    match verdict {
        Verdict::Crash(winner) | Verdict::Win(winner) => {
            let name = m.fighters[winner].name.clone();
            broadcast_sm(
                world,
                arena,
                sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH,
                &[SmParam::Text(name)],
            );
            update(world, &m, winner, |n| n.comp_won += 1);
            update(world, &m, 1 - winner, |n| n.comp_lost += 1);
        }
        Verdict::BothCrashed => {
            broadcast_sm(
                world,
                arena,
                sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE,
                &[],
            );
            for side in 0..2 {
                update(world, &m, side, |n| n.comp_lost += 1);
            }
        }
        Verdict::Tie => {
            broadcast_sm(
                world,
                arena,
                sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE,
                &[],
            );
            // J: Java's fought-out tie never calls `updateStat(COMP_DRAWN, 1)`
            // (only an unreachable both-offline branch does), so
            // `competitions_drawn` stays 0. The port counts the draw.
            for side in 0..2 {
                update(world, &m, side, |n| n.comp_drawn += 1);
            }
        }
        Verdict::Default(_) => {}
    }
    for side in 0..2 {
        if let Some(change) = change[side] {
            change_points(world, &m, side, change);
        }
    }

    if !matches!(verdict, Verdict::Default(_)) {
        for side in 0..2 {
            update(world, &m, side, |n| {
                n.comp_done += 1;
                n.comp_done_week += 1;
            });
        }
    }
    if let Verdict::Win(_) | Verdict::Tie = verdict {
        save_fight(world, &m, verdict);
    }
    reward(world, &m, verdict);
    notify(world, &m, verdict);

    stadium::broadcast(world, arena, &result_window(&m, verdict, points, change));
    super::save_all(world);
}

fn verdict(world: &World, m: &OlympiadMatch) -> Verdict {
    let unfit = [m.fighters[0].defaulted, m.fighters[1].defaulted];
    if unfit[0] || unfit[1] {
        return Verdict::Default(unfit);
    }
    let gone: [bool; 2] = std::array::from_fn(|i| {
        m.fighters[i].disconnected || !is_online(world, m.fighters[i].object_id)
    });
    match gone {
        [true, true] => return Verdict::BothCrashed,
        [true, false] => return Verdict::Crash(1),
        [false, true] => return Verdict::Crash(0),
        [false, false] => {}
    }
    let left: [f64; 2] = std::array::from_fn(|i| hp_and_cp(world, m.fighters[i].object_id));
    let dealt = [m.fighters[0].damage, m.fighters[1].damage];
    match (left[0] != 0.0, left[1] != 0.0) {
        (true, false) => Verdict::Win(0),
        (false, true) => Verdict::Win(1),
        (true, true) if dealt[0] > dealt[1] => Verdict::Win(0),
        (true, true) if dealt[1] > dealt[0] => Verdict::Win(1),
        _ => Verdict::Tie,
    }
}

/// HP and CP together; nothing for the dead and for less than half a point.
fn hp_and_cp(world: &World, oid: i32) -> f64 {
    let Some(v) = world.objects.get_component::<Vitals>(&oid) else {
        return 0.0;
    };
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&oid)
        .map_or(0.0, |p| p.cur_cp);
    let sum = v.cur_hp + cp;
    if v.dead || sum < 0.5 { 0.0 } else { sum }
}

fn points_of(world: &World, m: &OlympiadMatch, side: usize) -> i32 {
    world
        .olympiad
        .nobles
        .get(&m.fighters[side].object_id)
        .map_or(0, |n| n.points)
}

fn update(world: &mut World, m: &OlympiadMatch, side: usize, f: impl FnOnce(&mut NobleStats)) {
    if let Some(n) = world.olympiad.nobles.get_mut(&m.fighters[side].object_id) {
        f(n);
    }
}

/// `addPointsToParticipant` / `removePointsFromParticipant`: both fighters
/// read about it.
fn change_points(world: &mut World, m: &OlympiadMatch, side: usize, change: i32) {
    update(world, m, side, |n| n.points = (n.points + change).max(0));
    let sm = if change > 0 {
        sm_ids::C1_HAS_EARNED_S2_POINTS_IN_THE_OLYMPIAD_GAMES
    } else {
        sm_ids::C1_HAS_LOST_S2_POINTS_IN_THE_OLYMPIAD_GAMES
    };
    for f in &m.fighters {
        helpers::send_sm_to_player(
            world,
            f.object_id,
            sm,
            &[
                SmParam::Text(m.fighters[side].name.clone()),
                SmParam::Int(change.abs()),
            ],
        );
    }
}

fn broadcast_sm(world: &World, arena: usize, sm: i16, params: &[SmParam]) {
    stadium::broadcast(world, arena, &sp::system_message_with(sm, params));
}

/// `rewardParticipant`: the winner's marks, and the loser's after a bout
/// fought to the end.
fn reward(world: &mut World, m: &OlympiadMatch, verdict: Verdict) {
    let (winner, loser_too) = match verdict {
        Verdict::Win(w) => (w, true),
        Verdict::Crash(w) => (w, false),
        _ => return,
    };
    let win = world.cfg.olympiad.win_reward.clone();
    give(world, m.fighters[winner].object_id, &win);
    if loser_too {
        let lose = world.cfg.olympiad.loser_reward.clone();
        give(world, m.fighters[1 - winner].object_id, &lose);
    }
}

fn give(world: &mut World, object_id: i32, rewards: &[(i32, i64)]) {
    let Some(client_id) = helpers::client_for_player(world, object_id) else {
        return;
    };
    for &(item_id, count) in rewards {
        crate::game_loop::character::inventory::give_item_with_earned_message(
            world, client_id, object_id, item_id, count,
        );
    }
}

/// `ON_OLYMPIAD_MATCH_RESULT` and `rewardQuests`. F259: Java raises the event
/// twice more without a winner after every crash, which counts the winner's
/// bout again and ends their run of wins, and never raises it for a tie.
fn notify(world: &mut World, m: &OlympiadMatch, verdict: Verdict) {
    let ids = [m.fighters[0].object_id, m.fighters[1].object_id];
    let results: Vec<(i32, Option<bool>)> = match verdict {
        Verdict::Win(w) | Verdict::Crash(w) => {
            crate::game_loop::clans::mission::on_olympiad_result(
                world,
                Some(ids[w]),
                Some(ids[1 - w]),
            );
            vec![(ids[w], Some(true)), (ids[1 - w], Some(false))]
        }
        Verdict::BothCrashed | Verdict::Tie => {
            for id in ids {
                crate::game_loop::clans::mission::on_olympiad_result(world, None, Some(id));
            }
            ids.into_iter().map(|id| (id, None)).collect()
        }
        Verdict::Default(_) => return,
    };
    for (id, won) in results {
        crate::game_loop::quests::notify_olympiad_match_result(world, id, won);
    }
}

/// `saveResults`.
fn save_fight(world: &mut World, m: &OlympiadMatch, verdict: Verdict) {
    let time = commons::util::now_millis() - m.start_time;
    let classed = m.kind == CompetitionType::Classed;
    // A hero's page shows it without a restart.
    for side in 0..2 {
        let (own, opponent) = (&m.fighters[side], &m.fighters[1 - side]);
        if world.olympiad.is_crowned(own.object_id) {
            let fight = FightRecord {
                opponent: opponent.name.clone(),
                opponent_class: opponent.base_class,
                start: m.start_time,
                time,
                classed,
                won: match verdict {
                    Verdict::Win(w) => Some(w == side),
                    _ => None,
                },
            };
            super::apply_hero_fights(world, vec![(own.object_id, fight)]);
        }
    }
    let _ = world.db.send(DbCommand::SaveOlympiadFight {
        char_ids: [m.fighters[0].object_id, m.fighters[1].object_id],
        classes: [m.fighters[0].base_class, m.fighters[1].base_class],
        winner: match verdict {
            Verdict::Win(w) => w.to_i32() + 1,
            _ => 0,
        },
        start: m.start_time,
        time,
        classed,
    });
}

/// `ExOlympiadMatchResult`. A side with no change is the one that was ready
/// when the other defaulted: it has no row, but it is named (F259: Java reads
/// the first row of the winners' empty list and sends nothing).
fn result_window(
    m: &OlympiadMatch,
    verdict: Verdict,
    points: [i32; 2],
    change: [Option<i32>; 2],
) -> Vec<u8> {
    let winner = match verdict {
        Verdict::Win(w) | Verdict::Crash(w) => Some(w),
        Verdict::Default([true, false]) => Some(1),
        Verdict::Default([false, true]) => Some(0),
        _ => None,
    };
    // `winside` stays 2 when both defaulted.
    let win_side = match verdict {
        Verdict::Default([true, true]) => 2,
        _ => winner.map_or(0, |w| w.to_i32() + 1),
    };
    let row = |side: usize| {
        change[side].map(|change| {
            let f = &m.fighters[side];
            sp::OlympiadResultRow {
                name: f.name.clone(),
                clan_name: f.clan_name.clone(),
                clan_id: f.clan_id,
                class_id: f.base_class,
                damage: f.damage,
                points: points[side] + change,
                change,
            }
        })
    };
    let first = winner.unwrap_or(1);
    let tie = winner.is_none();
    sp::ex_olympiad_match_result(
        tie,
        win_side,
        &m.fighters[first].name,
        row(first).as_ref(),
        row(1 - first).as_ref(),
    )
}

/// Java's `olympiad` logger. Match outcomes decide hero status, so they are
/// kept whatever the diagnostic settings (Java asks `OlympiadLogFights`).
fn record(world: &World, m: &OlympiadMatch, verdict: Verdict, stake: i32) {
    let side = |i: usize| {
        let f = &m.fighters[i];
        serde_json::json!({
            "name": f.name,
            "oid": f.object_id,
            "hp_cp": hp_and_cp(world, f.object_id),
            "damage": f.damage,
        })
    };
    commons::audit::record(
        commons::audit::Category::Olympiad,
        serde_json::json!({
            "outcome": format!("{verdict:?}"),
            "stadium": m.arena,
            "classed": m.kind == CompetitionType::Classed,
            "stake": stake,
            "one": side(0),
            "two": side(1),
        }),
    );
}
