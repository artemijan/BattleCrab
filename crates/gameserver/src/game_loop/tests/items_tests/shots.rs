use super::*;
use data::item_data::kinds::{CrystalType, ItemHandler};
use data::model::ShotType;

fn spawn_dummy(world: &mut World) -> i32 {
    let npc_oid = NPC_OID + 9;
    spawn_monster(world, npc_oid, 40, 0, 1_000_000);
    npc_oid
}

#[test]
fn a_soulshot_of_the_weapons_grade_charges_it() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    shot_weapon(&mut world, 9500, CrystalType::D, 2, 2);
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    grant_and_equip(&mut world, 3001, 1, 9500);
    let [c_grade, d_grade] = [(1464, CrystalType::C, 2151), (1463, CrystalType::D, 2150)].map(
        |(item_id, grade, visual)| {
            let shot = shot_template(item_id, grade, ItemHandler::SoulShots, visual);
            world.data.item_data.insert_for_test(shot);
            inventory::add_inventory_item(&mut world, 3001, item_id, 10).unwrap()[0]
        },
    );
    drain(&mut a_rx);

    items::use_equipable_item(&mut world, 1, 3001, c_grade);
    assert!(
        !world.player(3001).is_charged_shot(ShotType::Soulshots),
        "wrong-grade shot not charged"
    );
    assert_eq!(item_count(&world, 3001, 1464), 10, "nothing consumed");
    drain(&mut a_rx);

    items::use_equipable_item(&mut world, 1, 3001, d_grade);
    assert!(
        world.player(3001).is_charged_shot(ShotType::Soulshots),
        "soulshot charged"
    );
    assert_eq!(
        item_count(&world, 3001, 1463),
        8,
        "weapon.soulShotCount (2) consumed"
    );
    let packets = drain(&mut a_rx);
    assert!(
        has_opcode(&packets, server_packets::opcodes::SYSTEM_MESSAGE),
        "enable message sent"
    );
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE
                && i32::from_le_bytes(p[13..17].try_into().unwrap()) == 2150),
        "shot visual (skill 2150) broadcast"
    );
}

#[test]
fn soulshot_consumed_on_hit_doubles_melee_damage() {
    // A non-miss swing consumes five rolls in order: miss (1000), shield rate
    // (100), perfect shield (100), crit (100), random damage (2r+1).
    const SWING_ROLLS: [i32; 5] = [0, 0, 0, 99, 10];
    fn attack_damage_and_flags(packets: &[Vec<u8>]) -> (i32, i32) {
        let atk = packets
            .iter()
            .find(|p| p[0] == server_packets::opcodes::ATTACK)
            .expect("Attack broadcast");
        (
            i32::from_le_bytes(atk[13..17].try_into().unwrap()),
            i32::from_le_bytes(atk[17..21].try_into().unwrap()),
        )
    }

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = spawn_dummy(&mut world);
    drain(&mut a_rx);

    world.force_rolls(SWING_ROLLS);
    combat::do_auto_attack(&mut world, 3001, npc_oid);
    let (base_dmg, base_flags) = attack_damage_and_flags(&drain(&mut a_rx));
    assert_eq!(base_flags & 0x08, 0, "no soulshot flag without a charge");

    world.player_mut(3001).charge_shot(ShotType::Soulshots);
    world.force_rolls(SWING_ROLLS);
    combat::do_auto_attack(&mut world, 3001, npc_oid);
    let (ss_dmg, ss_flags) = attack_damage_and_flags(&drain(&mut a_rx));

    // Both are rounded to `int` on the wire, so each is up to half a point off.
    assert!(
        (f64::from(ss_dmg) - f64::from(base_dmg) * 2.01).abs() <= 1.505,
        "soulshot is ×2.01 ({ss_dmg} vs {base_dmg})"
    );
    assert_ne!(ss_flags & 0x08, 0, "SHOT_USED flag set");
    assert!(
        !world.player(3001).is_charged_shot(ShotType::Soulshots),
        "shot consumed"
    );
}

fn damage_bare_and_charged(
    world: &mut World,
    npc_oid: i32,
    skill: &Skill,
    shot: ShotType,
    rolls: &[i32],
) -> (f64, f64) {
    let start_hp = nvit(world, npc_oid).cur_hp;
    let cast = |world: &mut World| {
        world.force_rolls(rolls.iter().copied());
        effects::apply_skill_effects(world, 3001, npc_oid, skill);
        start_hp - nvit(world, npc_oid).cur_hp
    };
    let bare = cast(world);
    world.vitals_mut(npc_oid).cur_hp = start_hp;
    world.player_mut(3001).charge_shot(shot);
    let charged = cast(world);
    effects::shots::uncharge_cast_shot(world, 3001, skill);
    (bare, charged)
}

#[test]
fn spiritshot_doubles_magic_damage_and_is_consumed() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    zero_random_damage(&mut world, 3001);
    let npc_oid = spawn_dummy(&mut world);
    let skill = skill_by_id(&world, 1177, 1).expect("Wind Strike");
    assert_eq!(skill.magic_type, 1, "test skill must be magic");
    drain(&mut a_rx);

    // The trailing 0 pins the `MagicFailures` roll; unforced it resists about
    // 3% of the time and halves the damage.
    let rolls = [999_999, 0];
    let (base, ss) =
        damage_bare_and_charged(&mut world, npc_oid, &skill, ShotType::Spiritshots, &rolls);
    assert!(base > 0.0, "control nuke dealt damage");

    assert!(
        (ss - base * 2.01).abs() < 1e-6,
        "spiritshot is ×(2 + SHOTS_BONUS/100) ({ss} vs {base})"
    );
    assert!(
        !world.player(3001).is_charged_shot(ShotType::Spiritshots),
        "spiritshot consumed"
    );
}

#[test]
fn physical_skill_damages_monster_and_soulshot_doubles() {
    use data::model::components::stats::CombatStats;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = spawn_dummy(&mut world);
    let skill = skill_by_id(&world, 3, 1).expect("Power Strike");
    assert_eq!(skill.magic_type, 0, "test skill must be physical");
    world
        .objects
        .get_component_mut::<CombatStats>(&3001)
        .unwrap()
        .random_dmg = 0;
    drain(&mut a_rx);

    // Four rolls per cast, in order: magic crit (drawn even for a physical
    // skill), two shield rolls, skill crit.
    let rolls = [999_999; 4];
    let (base, ss) =
        damage_bare_and_charged(&mut world, npc_oid, &skill, ShotType::Soulshots, &rolls);
    assert!(
        base > 0.0,
        "physical skill dealt damage (was a silent no-op before)"
    );

    assert!(
        (ss - base * 2.01).abs() < 1e-6,
        "soulshot is ×(2 + SHOTS_BONUS/100) on a physical skill ({ss} vs {base})"
    );
    assert!(
        !world.player(3001).is_charged_shot(ShotType::Soulshots),
        "soulshot consumed"
    );
}

#[test]
fn auto_soulshot_toggle_activates_and_recharges() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    shot_weapon(&mut world, 9500, CrystalType::D, 1, 1);
    world.data.item_data.insert_for_test(shot_template(
        1463,
        CrystalType::D,
        ItemHandler::SoulShots,
        2150,
    ));
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    grant_and_equip(&mut world, 3001, 1, 9500);
    inventory::add_inventory_item(&mut world, 3001, 1463, 10);
    drain(&mut a_rx);

    let mut body = Vec::new();
    body.extend_from_slice(&1463i32.to_le_bytes());
    body.extend_from_slice(&1i32.to_le_bytes());
    body.extend_from_slice(&0i32.to_le_bytes());
    items::handle_request_auto_soul_shot(&mut world, 1, &body);

    assert!(
        world.player(3001).auto_shots.contains(&1463),
        "item recorded for auto-use"
    );
    assert!(
        world.player(3001).is_charged_shot(ShotType::Soulshots),
        "charged on activation"
    );
    let packets = drain(&mut a_rx);
    assert!(
        packets.iter().any(|p| p[0] == server_packets::opcodes::EX
            && i16::from_le_bytes(p[1..3].try_into().unwrap())
                == server_packets::opcodes::EX_AUTO_SOUL_SHOT),
        "ExAutoSoulShot ack sent"
    );

    let npc_oid = spawn_dummy(&mut world);
    drain(&mut a_rx);

    world.force_rolls([0, 99, 10]);
    combat::do_auto_attack(&mut world, 3001, npc_oid);
    drain(&mut a_rx);
    world.force_rolls([0, 99, 10]);
    combat::do_auto_attack(&mut world, 3001, npc_oid);
    let atk = drain(&mut a_rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::ATTACK)
        .expect("Attack");
    assert_ne!(
        i32::from_le_bytes(atk[17..21].try_into().unwrap()) & 0x08,
        0,
        "auto-shot re-charged and was spent on the 2nd swing"
    );
    assert_eq!(
        world.bag(3001).count_of(1463),
        8,
        "activation + one auto-recharge consumed two shots"
    );
}

#[test]
fn a_reduced_soulshot_weapon_and_a_ruby() {
    const RUBY_LV3: i32 = 38857;
    const RUBY_LV3_SKILL: i32 = 17815;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    shot_weapon(&mut world, RUBY_LV3, CrystalType::D, 8, 2);
    let mut weapon = world.data.item_data.get(RUBY_LV3).unwrap().clone();
    weapon.reduced_soulshot_chance = 59;
    weapon.reduced_soulshot = 7;
    world.data.item_data.insert_for_test(weapon);
    world.data.item_data.insert_for_test(shot_template(
        1463,
        CrystalType::D,
        ItemHandler::SoulShots,
        2150,
    ));
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    grant_and_equip(&mut world, 3001, 1, RUBY_LV3);
    let shot_oid = inventory::add_inventory_item(&mut world, 3001, 1463, 20).unwrap()[0];
    let shots_left = |world: &World| world.bag(3001).count_of(1463);
    drain(&mut a_rx);

    world.force_roll(58);
    items::use_equipable_item(&mut world, 1, 3001, shot_oid);
    assert_eq!(shots_left(&world), 13, "7 spent, not 8");
    let visuals: Vec<i32> = drain(&mut a_rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .map(|p| i32::from_le_bytes(p[13..17].try_into().unwrap()))
        .collect();
    assert_eq!(visuals, vec![RUBY_LV3_SKILL], "the ruby's, not the shot's");
    let bonus = world
        .comp::<data::model::components::stats::CombatStats>(3001)
        .shots_bonus();
    assert!((bonus - 1.075).abs() < 1e-9, "shots bonus {bonus}");

    world.player_mut(3001).uncharge_shot(ShotType::Soulshots);
    world.force_roll(59);
    items::use_equipable_item(&mut world, 1, 3001, shot_oid);
    assert_eq!(shots_left(&world), 5, "8 spent");
}
