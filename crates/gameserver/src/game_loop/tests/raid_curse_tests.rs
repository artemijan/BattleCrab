//! The raid curse — G23's named gate clause.

use super::*;
use crate::game_loop::npc::bosses::raid_curse;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::skills::abnormal::has_buff;

const PLAYER: i32 = 9950;
const CID: u32 = 1;
const BOSS: i32 = NPC_OID + 40;
const BOSS_NPC: i32 = 29001;
const MOB_NPC: i32 = 29002;

/// 4515 `RAID_CURSE2` — petrification, for laying hands on the boss.
const RAID_CURSE2: i32 = 4515;
/// 4215 `RAID_CURSE` — silence, for helping from a distance.
const RAID_CURSE: i32 = 4215;

fn curse_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, kind) in [(BOSS_NPC, "RaidBoss"), (MOB_NPC, "Monster")] {
        register_npc_hp(&mut world, id, kind, 20, 100_000.0);
    }
    for (id, effects) in [
        (
            RAID_CURSE2,
            vec![model::skill::effects::SkillEffect::BlockActions {
                allowed_skills: vec![],
            }],
        ),
        (
            RAID_CURSE,
            vec![model::skill::effects::SkillEffect::StatModifier(
                stat_modifier(Stat::RunSpeed, model::stats::StatModifierType::Diff, -1.0),
            )],
        ),
    ] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            abnormal_time: 120,
            effects,
            ..Default::default()
        });
    }
    (world, db, l)
}

/// [`PLAYER`] at `level`, 60 off [`BOSS`]: a level 20 `npc_id`.
fn facing(npc_id: i32, level: i32) -> World {
    let (mut world, ..) = curse_world();
    let _ = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, BOSS, npc_id, "RaidBoss", 20, 60, 0, 0);
    world.player_mut(PLAYER).level = level;
    world
}

/// An over-levelled attacker is petrified. The boss is level 20, so 29 is the
/// first cursed level (Java's `> level + 8`), the boundary an "improvement" to
/// `>= 8` would move. An ordinary monster never curses, however over-levelled
/// the attacker, and `DisableRaidCurse` is honoured rather than assumed.
///
/// Round 9: `attacker.getLevel()` — any creature over the gap is cursed, not
/// only a player: a summon (by its own level) or, as here, an NPC.
#[test]
fn attacking_a_raid_boss_nine_levels_below_curses_the_attacker() {
    for (label, npc_id, level, disabled, cursed) in [
        ("nine above", BOSS_NPC, 29, false, true),
        ("eight above", BOSS_NPC, 28, false, false),
        ("an ordinary monster", MOB_NPC, 80, false, false),
        ("DisableRaidCurse", BOSS_NPC, 40, true, false),
    ] {
        let mut world = facing(npc_id, level);
        world.cfg.npc.disable_raid_curse = disabled;
        raid_curse::on_raid_attacked(&mut world, BOSS, PLAYER);
        assert_eq!(has_buff(&world, PLAYER, RAID_CURSE2), cursed, "{label}");
    }

    let mut world = facing(BOSS_NPC, 20);
    let hitter = BOSS + 1;
    add_test_npc(&mut world, hitter, 29003, "Monster", 29, 80, 0, 0);
    raid_curse::on_raid_attacked(&mut world, BOSS, hitter);
    assert!(has_buff(&world, hitter, RAID_CURSE2), "an NPC attacker");
}

/// Casting a **bad** skill near a boss that is fighting petrifies; a **good**
/// one silences. This is the clause the damage-side check never sees — a
/// high-level player buffing a low-level party from outside the fight. An
/// **idle** boss curses nobody, which keeps ordinary travel past a spawn point
/// safe.
#[test]
fn casting_near_a_raid_boss_curses_by_skill_kind_only_while_it_fights() {
    for (is_bad, expected) in [(true, RAID_CURSE2), (false, RAID_CURSE)] {
        let mut world = facing(BOSS_NPC, 40);
        raid_curse::on_skill_cast_near_raid(&mut world, PLAYER, is_bad);
        assert!(
            !has_buff(&world, PLAYER, expected),
            "is_bad={is_bad}: an idle boss does not curse"
        );

        // The boss must be in combat: someone else is fighting it.
        add_hate(&mut world, BOSS, PLAYER + 1, 0.0, 100.0);
        crate::game_loop::combat::npc_client_start_auto_attack(&mut world, BOSS);
        raid_curse::on_skill_cast_near_raid(&mut world, PLAYER, is_bad);
        assert!(
            has_buff(&world, PLAYER, expected),
            "is_bad={is_bad} should apply {expected}"
        );
    }
}

/// End-to-end through the real damage path: the helper being right proves
/// nothing if `apply_physical_damage` never calls it. Also pins Java's
/// ordering — *"in retail you deal damage to raid before curse"* — so the hit
/// that earns the curse still lands.
#[test]
fn a_real_hit_curses_and_still_deals_its_damage() {
    let mut world = facing(BOSS_NPC, 40);

    let before = world.vitals(BOSS).cur_hp;
    combat::apply_physical_damage(
        &mut world,
        PLAYER,
        BOSS,
        500.0,
        combat::DamageHit::default(),
    );

    assert!(
        has_buff(&world, PLAYER, RAID_CURSE2),
        "the attacker was cursed"
    );
    assert!(
        world.vitals(BOSS).cur_hp < before,
        "and the hit still dealt its damage"
    );
}

// ---------------------------------------------------------------------------
// Raid points (slice 2)
// ---------------------------------------------------------------------------

fn points_of(world: &World, oid: i32) -> i32 {
    world.player(oid).raidboss_points
}

/// [`facing`] with `npc_id` worth 100 raid points, all its damage the player's.
fn worth_a_hundred(npc_id: i32) -> World {
    let mut world = facing(npc_id, 20);
    let mut t = world.data.npc_data.get(npc_id).unwrap().clone();
    (t.raid_points, t.exp) = (100.0, 1000.0);
    world.data.npc_data.insert_for_test(t);
    add_hate(&mut world, BOSS, PLAYER, 0.0, 500.0);
    world
}

/// Killing a raid boss awards its raid points to the top damage dealer, times
/// `RateRaidbossPointsReward`. An ordinary monster awards none, however much
/// damage was done.
#[test]
fn only_a_raid_boss_awards_its_raid_points_at_the_rate() {
    for (npc_id, rate, points) in [
        (BOSS_NPC, 1.0, 100),
        (BOSS_NPC, 3.0, 300),
        (MOB_NPC, 1.0, 0),
    ] {
        let mut world = worth_a_hundred(npc_id);
        world.cfg.rates.rate_raidboss_points = rate;
        npc_do_die(&mut world, BOSS, PLAYER);
        assert_eq!(points_of(&world, PLAYER), points, "{npc_id} at x{rate}");
    }
}

/// A party **splits** the award among those in range of the corpse — the
/// member who dealt no damage included — and hanging back costs you the
/// reward.
#[test]
fn a_party_splits_the_raid_points_among_those_in_range() {
    let mut world = worth_a_hundred(BOSS_NPC);
    let (near, far) = (PLAYER + 1, PLAYER + 2);
    let _rx2 = ingame_caster(&mut world, CID + 1, near, 40, 0);
    let _rx3 = ingame_caster(&mut world, CID + 2, far, 40, 0);
    make_party(&mut world, &[PLAYER, near, far], LootRule::FindersKeepers);
    world.position_mut(far).x += 100_000;

    npc_do_die(&mut world, BOSS, PLAYER);
    assert_eq!(
        [PLAYER, near, far].map(|oid| points_of(&world, oid)),
        [50, 50, 0],
        "split two ways, none out of range"
    );
}

/// `<acquire raidPoints>` is read, and an NPC without it is worth none.
#[test]
fn raid_points_are_read_from_the_acquire_tag() {
    use data::npc_data::{NPCS_DIR, NpcData};

    let xml = r#"<list>
        <npc id="41300" level="60" type="RaidBoss" name="Worth">
            <acquire exp="1000" sp="100" raidPoints="321.5" />
        </npc>
        <npc id="41301" level="60" type="RaidBoss" name="Worthless">
            <acquire exp="1000" sp="100" />
        </npc>
    </list>"#;
    let npcs = crate::game_loop::testutils::with_datapack_file(NPCS_DIR, xml, NpcData::load_from);
    assert_eq!(npcs.get(41_300).unwrap().raid_points, 321.5);
    assert_eq!(npcs.get(41_301).unwrap().raid_points, 0.0);
}

/// `SkillCaster.callSkill`'s per-target check: a skill aimed **at** the boss
/// curses even while it is idle when it is bad; a good one only when the boss
/// is fighting the caster.
#[test]
fn a_skill_aimed_at_a_raid_boss_curses_by_skill_kind_and_aggro() {
    let mut world = facing(BOSS_NPC, 40);

    raid_curse::on_skill_target(&mut world, PLAYER, BOSS, false);
    assert!(
        !has_buff(&world, PLAYER, RAID_CURSE),
        "a good skill on an idle boss is free"
    );

    raid_curse::on_skill_target(&mut world, PLAYER, BOSS, true);
    assert!(
        has_buff(&world, PLAYER, RAID_CURSE2),
        "a bad skill on the boss petrifies, idle or not"
    );

    add_hate(&mut world, BOSS, PLAYER, 100.0, 0.0);
    raid_curse::on_skill_target(&mut world, PLAYER, BOSS, false);
    assert!(
        has_buff(&world, PLAYER, RAID_CURSE),
        "a good skill on a boss fighting the caster silences"
    );
}
