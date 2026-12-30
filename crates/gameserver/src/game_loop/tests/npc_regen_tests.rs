//! NPC HP/MP regeneration (G21 slice 6) — `CreatureStatus.doRegeneration` for
//! the non-player half.

use super::*;

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const MOB_ID: i32 = 43000;
const RAID_ID: i32 = 43001;

fn regen_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, type_name) in [(MOB_ID, "Monster"), (RAID_ID, "RaidBoss")] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = type_name.into();
        t.name = format!("Regen {id}");
        t.level = 20;
        t.base_hp_max = 1000.0;
        t.base_mp_max = 500.0;
        // 8.5 is the most common hpRegen in the datapack (5467 templates).
        t.base_hp_reg = 8.5;
        t.base_mp_reg = 2.0;
        world.data.npc_data.insert_for_test(t);
    }
    (world, db, l)
}

fn place(world: &mut World, npc_id: i32, cur_hp: f64) -> i32 {
    add_test_npc(world, NPC_OID, npc_id, "Monster", 20, 100, 0, 0);
    let v = world.vitals_mut(NPC_OID);
    // `add_test_npc` hard-codes a 100/50 pool; raise it *before* setting the
    // current values, or `cur_hp` lands above `max_hp` and the regen tick
    // (rightly) treats the mob as already full.
    v.max_hp = 1000;
    v.max_mp = 500;
    v.cur_hp = cur_hp;
    v.cur_mp = 500.0;
    NPC_OID
}

/// Fire `n` regen beats on every wounded NPC (the formula, not the task phase).
fn regen(world: &mut World, n: usize) {
    for _ in 0..n {
        crate::game_loop::stats::regen::regen_all_npcs_now(world);
    }
}

/// NPC regen is the bare template value — no levelMod, no CON bonus, no
/// standing multiplier (all of those live inside Java's isPlayer() branch) —
/// times the configured multiplier, which is a raid boss's own.
#[test]
fn a_wounded_npc_heals_at_its_template_rate() {
    for (label, npc_id, raid_multiplier, healed_to) in [
        ("a mob", MOB_ID, 1.0, 508.5),
        ("a mob, raids doubled", MOB_ID, 2.0, 508.5),
        ("a raid boss, raids doubled", RAID_ID, 2.0, 517.0),
    ] {
        let (mut world, _db, _l) = regen_world();
        world.cfg.npc.raid_hp_regen_multiplier = raid_multiplier;
        world.cfg.npc.hp_regen_multiplier = 1.0;
        let oid = place(&mut world, npc_id, 500.0);
        world.vitals_mut(oid).cur_mp = 100.0;

        regen(&mut world, 1);

        assert_eq!(hp(&world, oid), healed_to, "{label}: 8.5 hpRegen");
        assert_eq!(mp_of(&world, oid), 102.0, "{label}: 2.0 mpRegen");
    }
}

#[test]
fn regen_stops_at_full_hp_and_never_starts_on_a_corpse() {
    for (label, from, dead, to) in [
        ("nearly full", 995.0, false, 1000.0),
        ("dead", 0.0, true, 0.0),
    ] {
        let (mut world, _db, _l) = regen_world();
        let oid = place(&mut world, MOB_ID, from);
        world.vitals_mut(oid).dead = dead;
        regen(&mut world, 5);
        assert_eq!(hp(&world, oid), to, "{label}");
    }
}

#[test]
fn regen_continues_during_combat() {
    // Java's regen task never checks an in-combat flag — it only stops when
    // dead or full. A high-regen boss therefore makes a long fight a DPS race,
    // which is the intended retail behaviour, not an oversight.
    let (mut world, _db, _l) = regen_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let oid = place(&mut world, MOB_ID, 500.0);
    add_hate(&mut world, oid, PLAYER, 100.0, 100.0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&oid) {
        ai.intention = NpcIntention::Attack;
    }

    regen(&mut world, 1);

    assert_eq!(hp(&world, oid), 508.5, "an engaged mob still regenerates");
}

/// Nearby clients get the refreshed HP bar of a healing mob, and nothing about
/// one at full HP/MP: every such NPC in the world would otherwise emit a
/// StatusUpdate every 3 s, tens of thousands of packets for no visible change.
#[test]
fn only_a_healing_mob_broadcasts_its_hp_bar() {
    let (mut world, _db, _l) = regen_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let oid = place(&mut world, MOB_ID, 500.0);
    drain(&mut out);

    regen(&mut world, 1);
    assert!(
        has_opcode(&drain(&mut out), server_packets::opcodes::STATUS_UPDATE),
        "wounded"
    );

    world.vitals_mut(oid).cur_hp = 1000.0;
    regen(&mut world, 3);
    assert!(
        !has_opcode(&drain(&mut out), server_packets::opcodes::STATUS_UPDATE),
        "full"
    );
}

/// `<vitals hpRegen mpRegen>`: both rates reach the template, each its own.
#[test]
fn a_template_reads_both_regen_rates() {
    let data = with_datapack_file(
        data::npc_data::NPCS_DIR,
        r#"<list><npc id="43002" level="20" type="Monster" name="Regen">
            <stats><vitals hp="1000" hpRegen="8.5" mp="500" mpRegen="3.25" /></stats>
        </npc></list>"#,
        data::npc_data::NpcData::load_from,
    );
    let t = data.get(43002).expect("the made-up mob");
    assert_eq!((t.base_hp_reg, t.base_mp_reg), (8.5, 3.25));
}

/// Round 8: `RegenHPFinalizer` / `RegenMPFinalizer` end in
/// `Stat.defaultValue(creature, stat, baseValue)` for an NPC as well, so an
/// `HpRegen` / `MpRegen` buff moves a mob's rate: the template's 8.5 under a
/// +100 % pump and a flat +1.5 is `8.5 × 2 + 1.5` = 18.5 per tick; MP 2 × 2 = 4.
#[test]
fn regen_buffs_move_an_npcs_rate() {
    use data::model::stats::{Stat, StatModifierType};
    let (mut world, _db, _l) = regen_world();
    let oid = place(&mut world, MOB_ID, 500.0);
    world.vitals_mut(oid).cur_mp = 100.0;
    world.objects.add_components(
        &oid,
        data::model::components::skills::Buffs(vec![
            data::model::skill::active_buff::ActiveBuff::passive_pump(
                1,
                1,
                vec![
                    stat_modifier(Stat::RegenerateHpRate, StatModifierType::Per, 100.0),
                    stat_modifier(Stat::RegenerateHpRate, StatModifierType::Diff, 1.5),
                    stat_modifier(Stat::RegenerateMpRate, StatModifierType::Per, 100.0),
                ],
            ),
        ]),
    );

    regen(&mut world, 1);

    assert_eq!(hp(&world, oid), 518.5);
    assert_eq!(world.vitals(oid).cur_mp, 104.0);
}
