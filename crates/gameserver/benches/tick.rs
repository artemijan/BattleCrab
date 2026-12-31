//! Run: `cargo bench -p gameserver --features bench-api --bench tick`.
//! `world.tick` stays static so movers and AI do not drift across iterations.
use commons::number::ToNumber;
use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use gameserver::game_loop::bench_api as api;

const TOWN: (i32, i32, i32) = (82698, 148_638, -3473);

const TOWN_PLAYERS: usize = 100;
const FIELD_PLAYERS: usize = 300;
const FIRST_OID: i32 = 1_000_000;

fn bench(c: &mut Criterion) {
    let mut bw = api::dist_world(gameserver::scripts::install);

    let mut cid: u32 = 1;
    let mut oid: i32 = FIRST_OID;
    for i in 0..TOWN_PLAYERS.to_i32() {
        bw.add_player(
            cid,
            oid,
            TOWN.0 + (i % 10) * 40,
            TOWN.1 + (i / 10) * 40,
            TOWN.2,
        );
        cid += 1;
        oid += 1;
    }
    let town_oid = FIRST_OID;

    let spots = api::monster_positions(&mut bw.world, FIELD_PLAYERS, 97);
    assert!(
        spots.len() >= FIELD_PLAYERS / 2,
        "dist spawn data present? got only {} monster spots",
        spots.len()
    );
    for (x, y, z) in spots {
        bw.add_player(cid, oid, x + 30, y + 30, z);
        cid += 1;
        oid += 1;
    }
    bw.drain();

    let mut g = c.benchmark_group("tick");
    g.sample_size(30).measurement_time(Duration::from_secs(8));

    g.bench_function("movement_tick_idle_400p", |b| {
        b.iter(|| api::movement_tick(black_box(&mut bw.world)));
    });
    bw.drain();

    g.bench_function("stance_pvp_ticks_400p", |b| {
        b.iter(|| {
            api::stance_tick(black_box(&mut bw.world));
            api::pvp_flag_tick(black_box(&mut bw.world));
        });
    });
    g.bench_function("effect_zone_ticks_400p", |b| {
        b.iter(|| api::effect_zone_ticks(black_box(&mut bw.world)));
    });
    g.bench_function("item_audit_drain_400p", |b| {
        b.iter(|| api::drain_item_audit(black_box(&mut bw.world)));
    });

    g.bench_function("regen_tick_full_hp_400p", |b| {
        b.iter(|| api::regen_tick(black_box(&mut bw.world)));
    });
    g.bench_function("npc_regen_tick_35k_full", |b| {
        b.iter(|| api::npc_regen_tick(black_box(&mut bw.world)));
    });
    g.bench_function("weight_sweep_400p", |b| {
        b.iter(|| api::weight_sweep(black_box(&mut bw.world)));
    });
    bw.drain();

    g.bench_function("revalidate_zone_town_player", |b| {
        b.iter(|| api::revalidate_zone(black_box(&mut bw.world), town_oid));
    });
    let pkt: Vec<u8> = vec![0x2Du8, 0, 0, 0, 0, 1, 0, 0, 0];
    g.bench_function("broadcast_town_100p", |b| {
        b.iter(|| api::broadcast_including_self(black_box(&bw.world), town_oid, &pkt));
        bw.drain();
    });
    let (bx, by, bz) = (TOWN.0, TOWN.1, TOWN.2);
    let mut flip = false;
    g.bench_function("region_crossing_town", |b| {
        b.iter(|| {
            flip = !flip;
            let x = if flip { bx + 2400 } else { bx };
            api::relocate(black_box(&mut bw.world), town_oid, x, by, bz);
        });
    });
    bw.drain();

    // This one mutates AI state (aggro lists fill, mobs start chasing), so it
    // stays last.
    g.bench_function("npc_ai_tick_400p_mixed", |b| {
        b.iter(|| api::npc_ai_tick(black_box(&mut bw.world)));
        bw.drain();
    });

    for i in 0..50u32 {
        let o = FIRST_OID + i.to_i32();
        api::begin_move(
            &mut bw.world,
            1 + i,
            o,
            (TOWN.0 + 3000, TOWN.1 + 3000, TOWN.2),
        );
    }
    bw.drain();
    g.bench_function("movement_tick_50_movers_400p", |b| {
        b.iter(|| api::movement_tick(black_box(&mut bw.world)));
        bw.drain();
    });

    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
