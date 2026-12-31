//! A mass `PvP` in one place, measured as whole ticks.
//!
//! 100, 300 and 500 level-85 players stand in one crowd in the open field and
//! fight, through the real packet dispatch: a third walk somewhere else in the
//! crowd and a third cast, each once a second; a third swing at a neighbour,
//! picking a new one every five seconds. The live loop's own tick steps run
//! after the packets. A tick's time is what the game
//! thread spends of its 100 ms budget: the packets' handling plus the steps.
//!
//! Not in the figure: encryption and the socket writes (network threads),
//! the database, pathfinding (its own thread, off here). HP, MP and CP are topped
//! up between ticks, so nobody dies and the crowd stays the same size.
//!
//! Run: `cargo bench -p gameserver --features bench-api --bench mass_pvp`,
//! with a crowd size after `--` for that one alone.
use commons::number::ToNumber;
use std::time::{Duration, Instant};

use gameserver::game_loop::bench_api as api;

/// Open field between Giran and its castle.
const FIELD: (i32, i32, i32) = (104_000, 146_000, -3_400);
const FIRST_OID: i32 = 1_000_000;
/// Units between neighbours of the crowd's grid.
const SPACING: i32 = 45;
/// Ticks run before the measuring starts: everyone is in the fight by then.
const WARM_UP: usize = 50;
const MEASURED: usize = 200;
const BUDGET: Duration = Duration::from_millis(100);

const HUMAN_FIGHTER: i32 = 88; // Duelist
const HUMAN_MAGE: i32 = 94; // Archmage
const HYDRO_BLAST: (i32, i32) = (1235, 28);
const AURA_FLASH: (i32, i32) = (1417, 5);

const ACTION: u8 = 0x1F;
const ATTACK_REQUEST: u8 = 0x32;
const MAGIC_SKILL_USE: u8 = 0x39;
const MOVE_TO_LOCATION: u8 = 0x0F;

/// What the fight must show the clients, or it is not one.
const SENT_IN_A_FIGHT: [(u8, &str); 3] = [
    (0x2F, "MoveToLocation"),
    (0x33, "Attack"),
    (0x48, "MagicSkillUse"),
];

fn packet(opcode: u8, ints: &[i32], tail: &[u8]) -> Vec<u8> {
    let mut out = vec![opcode];
    for i in ints {
        out.extend_from_slice(&i.to_le_bytes());
    }
    out.extend_from_slice(tail);
    out
}

struct Crowd {
    world: api::BenchWorld,
    size: i32,
    /// A fixed xorshift, so every run gives the same orders.
    seed: u64,
}

impl Crowd {
    fn new(size: i32) -> Self {
        let mut world = api::dist_world(gameserver::scripts::install);
        world.load_config_and_geodata();
        let columns = f64::from(size).sqrt().ceil().to_i32();
        for i in 0..size {
            let x = FIELD.0 + (i % columns) * SPACING;
            let y = FIELD.1 + (i / columns) * SPACING;
            let z = api::ground_z(&world.world, x, y, FIELD.2);
            let (class_id, skills): (i32, &[(i32, i32)]) = if i % 3 == 2 {
                (HUMAN_MAGE, &[HYDRO_BLAST, AURA_FLASH])
            } else {
                (HUMAN_FIGHTER, &[])
            };
            world.add_fighter(
                1 + i.cast_unsigned(),
                FIRST_OID + i,
                class_id,
                (x, y, z),
                skills,
            );
        }
        assert!(
            !api::in_peace_zone(&world.world, FIRST_OID),
            "the crowd stands in a peace zone; nobody could fight"
        );
        world.drain();
        Self {
            world,
            size,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn below(&mut self, n: i32) -> i32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % u64::from(n.unsigned_abs())).to_i32()
    }

    /// The packets of the players whose turn this tick is: a tenth of them.
    fn orders(&mut self, tick: usize) -> Vec<(u32, Vec<u8>)> {
        let mut out = Vec::new();
        for i in (tick.to_i32() % 10..self.size).step_by(10) {
            let client = 1 + i.cast_unsigned();
            let me = FIRST_OID + i;
            let Some((x, y, z)) = api::position_of(&self.world.world, me) else {
                continue;
            };
            // Someone next in line, never oneself: a fighter picks one of the
            // two nearest casters, who stand still, a caster anyone.
            let ahead = if i % 3 == 1 {
                1 + 3 * self.below(2)
            } else {
                1 + self.below(10)
            };
            let target = FIRST_OID + (i + ahead) % self.size;
            let select = packet(ACTION, &[target, x, y, z], &[0]);
            match i % 3 {
                0 => {
                    let span = (f64::from(self.size).sqrt().to_i32() + 1) * SPACING;
                    let (tx, ty) = (FIELD.0 + self.below(span), FIELD.1 + self.below(span));
                    let tz = api::ground_z(&self.world.world, tx, ty, z);
                    out.push((
                        client,
                        packet(MOVE_TO_LOCATION, &[tx, ty, tz, x, y, z, 1], &[]),
                    ));
                }
                // The swings go on by themselves until the next pick.
                1 if (tick.to_i32() / 10 + i / 10) % 5 != 0 => {}
                1 => {
                    out.push((client, select));
                    out.push((client, packet(ATTACK_REQUEST, &[target, x, y, z], &[0])));
                }
                _ => {
                    out.push((client, select));
                    let skill = if self.below(4) == 0 {
                        AURA_FLASH.0
                    } else {
                        HYDRO_BLAST.0
                    };
                    out.push((client, packet(MAGIC_SKILL_USE, &[skill, 1], &[0])));
                }
            }
        }
        out
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn measure(size: i32) {
    let mut crowd = Crowd::new(size);
    let mut ticks: Vec<Duration> = Vec::with_capacity(MEASURED);
    let mut steps: Vec<(&'static str, Duration)> = Vec::new();
    let mut sent = [0u64; 256];
    let mut bytes = 0;
    for tick in 0..WARM_UP + MEASURED {
        for i in 0..size {
            api::fill_vitals(&mut crowd.world.world, FIRST_OID + i);
        }
        let orders = crowd.orders(tick);
        let mut timings = Vec::new();
        let start = Instant::now();
        for (client, order) in orders {
            crowd.world.client_packet(client, &order);
        }
        timings.push(("packets", start.elapsed()));
        crowd.world.tick(&mut timings);
        let took = start.elapsed();
        if tick < WARM_UP {
            crowd.world.drain();
            continue;
        }
        ticks.push(took);
        bytes += crowd.world.drain_counting(&mut sent);
        for (name, spent) in timings {
            match steps.iter_mut().find(|(n, _)| *n == name) {
                Some((_, total)) => *total += spent,
                None => steps.push((name, spent)),
            }
        }
    }
    assert_eq!(crowd.world.panics(), 0, "a step panicked; see the log");
    for (opcode, name) in SENT_IN_A_FIGHT {
        assert!(sent[opcode as usize] > 0, "no {name} was sent");
    }

    ticks.sort();
    let mean = ticks.iter().sum::<Duration>() / MEASURED.to_u32();
    println!("\n{size} players, {MEASURED} ticks");
    println!(
        "  tick: mean {:.1} ms, median {:.1}, p95 {:.1}, worst {:.1}; {} over the {} ms budget",
        ms(mean),
        ms(ticks[MEASURED / 2]),
        ms(ticks[MEASURED * 95 / 100]),
        ms(ticks[MEASURED - 1]),
        ticks.iter().filter(|&&t| t > BUDGET).count(),
        BUDGET.as_millis(),
    );
    steps.sort_by_key(|&(_, total)| std::cmp::Reverse(total));
    println!("  steps, mean ms a tick:");
    for (name, total) in steps.iter().take(7) {
        println!("    {name:<16} {:>8.3}", ms(*total) / MEASURED.to_f64());
    }
    let total: u64 = sent.iter().sum();
    // Bodies only: no frame headers, no TCP/IP.
    println!(
        "  sent to each player: {:.0} packets and {:.1} KB a second; to all: {:.1} MB a second",
        total.to_f64() * 10.0 / MEASURED.to_f64() / f64::from(size),
        bytes.to_f64() * 10.0 / MEASURED.to_f64() / f64::from(size) / 1e3,
        bytes.to_f64() * 10.0 / MEASURED.to_f64() / 1e6,
    );
    println!(
        "  packets sent: {} a tick, by opcode:",
        total / MEASURED as u64
    );
    let mut by_opcode: Vec<(usize, u64)> = sent.iter().copied().enumerate().collect();
    by_opcode.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    for (opcode, n) in by_opcode.iter().take(12).filter(|(_, n)| *n > 0) {
        println!("    0x{opcode:02X} {:>10}", n / MEASURED as u64);
    }
}

fn main() {
    // Cargo passes `--bench`; a number picks one crowd size.
    let only: Vec<i32> = std::env::args().filter_map(|a| a.parse().ok()).collect();
    let sizes = if only.is_empty() {
        vec![100, 300, 500]
    } else {
        only
    };
    for size in sizes {
        measure(size);
    }
}
