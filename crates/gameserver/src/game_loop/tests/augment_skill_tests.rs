use super::trigger_skill_tests::{MOB_ID, trigger_world};
use super::*;
use data::model::skill::effects::StatModifierEffect;

use crate::game_loop::commerce::multisell;
use crate::game_loop::skills::abnormal::has_buff;
use data::item_data::kinds::ItemKind;
use data::model::components::skills::{OptionSkills, OptionTriggers, SkillBook};
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;
use data::option_data::{OptionEntry, OptionSkillType, OptionTrigger};

const PLAYER: i32 = 8001;
const CID: u32 = 1;
const MOB_OID: i32 = NPC_OID;
const ACTIVE: i32 = 9910;
const PROC: i32 = 9911;

fn augment_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = trigger_world();

    for id in [ACTIVE, PROC] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            name: format!("Aug{id}"),
            is_continuous: true,
            abnormal_time: 60,
            abnormal_type: format!("AUG{id}"),
            target_type: TargetType::Target,
            effects: vec![SkillEffect::StatModifier(StatModifierEffect::default())],
            ..Default::default()
        });
    }
    (world, db, l)
}

fn select_mob(world: &mut World) {
    crate::game_loop::combat::target::set_ref(world, PLAYER, Some(MOB_OID));
}

fn active_option(id: i32) -> OptionEntry {
    OptionEntry {
        id,
        active_skills: vec![(ACTIVE, 1)],
        ..Default::default()
    }
}

fn proc_option(id: i32, kind: OptionSkillType, chance: f64) -> OptionEntry {
    OptionEntry {
        id,
        triggers: vec![OptionTrigger {
            skill_id: PROC,
            skill_level: 1,
            chance,
            kind,
        }],
        ..Default::default()
    }
}

const BLADE: i32 = 601;
const BLADE_OID: i32 = 9501;

fn give_augmented(world: &mut World, options: [i32; 2]) {
    let blade = gear(BLADE, ItemKind::Weapon, data::item_data::SLOT_R_HAND);
    world.data.item_data.insert_for_test(blade);
    give_item(world, PLAYER, BLADE_OID, BLADE, 1);
    let bag = world.bag_mut(PLAYER);
    bag.set_augmentation(BLADE_OID, 8723, options[0], options[1]);
}

fn equip_augmented(world: &mut World, options: [i32; 2]) {
    give_augmented(world, options);
    use_item(world, BLADE_OID);
}

fn granted(world: &World) -> Option<i32> {
    let skills = world.objects.get_component::<OptionSkills>(&PLAYER)?;
    skills.0.get(&ACTIVE).copied()
}

fn wearing_the_active() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = augment_world();
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.id_pool = 0x4200_0000..0x4200_0100;
    world.data.options.insert_for_test(active_option(4001));
    equip_augmented(&mut world, [4001, 0]);
    assert_eq!(
        known_skill_level(&world, PLAYER, ACTIVE),
        Some(1),
        "granted while worn"
    );
    (world, rx)
}

#[test]
fn an_augment_active_is_granted_castable_and_never_persisted() {
    let (mut world, _rx) = wearing_the_active();
    assert_eq!(granted(&world), Some(1), "granted into the transient set");
    assert!(
        !knows(&world, ACTIVE, PLAYER),
        "must never reach the persisted book — Java's addSkill(…, false)"
    );

    use_item(&mut world, BLADE_OID);
    assert_eq!(granted(&world), None, "taken back with the item");
    assert_eq!(known_skill_level(&world, PLAYER, ACTIVE), None);
}

#[test]
fn the_skill_book_wins_over_an_option_granting_the_same_skill() {
    let (mut world, ..) = augment_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.comp_mut::<SkillBook>(PLAYER).0.insert(ACTIVE, 7);
    world.comp_mut::<OptionSkills>(PLAYER).0.insert(ACTIVE, 1);
    assert_eq!(known_skill_level(&world, PLAYER, ACTIVE), Some(7));
}

#[test]
fn equipped_augments_are_reapplied_at_enter_world() {
    let (mut world, ..) = augment_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.data.options.insert_for_test(active_option(4001));
    give_augmented(&mut world, [4001, 0]);
    let World { objects, data, .. } = &mut world;
    let bag = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
    bag.equip_item(
        &data.item_data,
        BLADE_OID,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    assert_eq!(granted(&world), None, "nothing granted yet");

    crate::game_loop::stats::options::apply_equipped_item_options(&mut world, PLAYER);
    assert_eq!(
        granted(&world),
        Some(1),
        "the worn augment's active is back after login"
    );
}

fn facing_the_mob() -> World {
    let (mut world, ..) = augment_world();
    let _ = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB_OID, MOB_ID, "Monster", 5, 60, 0, 0);
    world
}

fn arm_trigger(world: &mut World, kind: OptionSkillType, chance: f64) {
    world.comp_mut::<OptionTriggers>(PLAYER).0.insert(
        PROC,
        OptionTrigger {
            skill_id: PROC,
            skill_level: 1,
            chance,
            kind,
        },
    );
}

#[test]
fn attack_and_critical_procs_split_on_criticality() {
    for (kind, crit, expect) in [
        (OptionSkillType::Attack, false, true),
        (OptionSkillType::Attack, true, false),
        (OptionSkillType::Critical, true, true),
        (OptionSkillType::Critical, false, false),
    ] {
        let mut world = facing_the_mob();
        world.id_pool = 0x4200_0000..0x4200_0100;
        world
            .data
            .options
            .insert_for_test(proc_option(4003, kind, 100.0));
        world.data.options.insert_for_test(OptionEntry {
            id: 4004,
            ..Default::default()
        });
        equip_augmented(&mut world, [4003, 4004]);
        select_mob(&mut world);
        assert!(
            world.comp::<OptionTriggers>(PLAYER).0.contains_key(&PROC),
            "the option registered its proc on equip"
        );

        combat::handle_attack_hit(&mut world, PLAYER, MOB_OID, 50, false, crit, 0);

        assert_eq!(
            has_buff(&world, MOB_OID, PROC),
            expect,
            "{kind:?} on crit={crit}"
        );
    }
}

#[test]
fn a_zero_chance_proc_never_fires() {
    let mut world = facing_the_mob();
    select_mob(&mut world);
    arm_trigger(&mut world, OptionSkillType::Attack, 0.0);

    for _ in 0..20 {
        combat::handle_attack_hit(&mut world, PLAYER, MOB_OID, 50, false, false, 0);
    }
    assert!(!has_buff(&world, MOB_OID, PROC));
}

#[test]
fn cast_procs_split_magic_from_physical_and_skip_static() {
    for (kind, magic_type, expect) in [
        (OptionSkillType::Magic, 1, true),
        (OptionSkillType::Magic, 0, false),
        (OptionSkillType::Attack, 0, true),
        (OptionSkillType::Attack, 1, false),
        (OptionSkillType::Magic, 2, false),
        (OptionSkillType::Attack, 2, false),
        (OptionSkillType::Critical, 0, false),
        (OptionSkillType::Critical, 1, false),
    ] {
        let mut world = facing_the_mob();
        select_mob(&mut world);
        arm_trigger(&mut world, kind, 100.0);

        effects::fire_option_cast_triggers(&mut world, PLAYER, MOB_OID, magic_type);

        assert_eq!(
            has_buff(&world, MOB_OID, PROC),
            expect,
            "{kind:?} on magic_type={magic_type}"
        );
    }
}

#[test]
fn a_proc_resolves_its_own_target_type() {
    for (target_type, selected, on_bearer, on_mob) in [
        (TargetType::Self_, true, true, false),
        (TargetType::Target, false, false, false),
    ] {
        let mut world = facing_the_mob();
        if selected {
            select_mob(&mut world);
        }
        let mut proc_skill = world.data.skill_data.get(PROC, 1).unwrap().clone();
        proc_skill.target_type = target_type;
        world.data.skill_data.insert_for_test(proc_skill);
        arm_trigger(&mut world, OptionSkillType::Attack, 100.0);

        combat::handle_attack_hit(&mut world, PLAYER, MOB_OID, 50, false, false, 0);

        assert_eq!(
            has_buff(&world, PLAYER, PROC),
            on_bearer,
            "{target_type:?} bearer"
        );
        assert_eq!(
            has_buff(&world, MOB_OID, PROC),
            on_mob,
            "{target_type:?} mob"
        );
    }
}

#[test]
fn destroying_a_worn_augmented_item_takes_its_option_back() {
    let by_protocol = |world: &mut World| {
        let before = world.bag(PLAYER).equipped_object_ids();
        let changes = world.bag_mut(PLAYER).remove_item(BLADE, 1);
        let unequipped = items::unequipped_by_removal(&before, &changes);
        assert_eq!(
            unequipped.iter().map(|i| i.object_id).collect::<Vec<_>>(),
            vec![BLADE_OID],
            "the protocol correctly identifies the destroyed worn item"
        );
        items::finish_equipped_item_destroyed(world, CID, PLAYER, &unequipped);
    };
    let by_item_id = |world: &mut World| {
        items::destroy_item_by_id(world, PLAYER, BLADE, 1);
    };
    let paths: [(&str, &dyn Fn(&mut World)); 2] = [
        ("the protocol", &by_protocol),
        ("destroy_item_by_id", &by_item_id),
    ];
    for (label, destroy) in paths {
        let (mut world, _rx) = wearing_the_active();
        destroy(&mut world);
        assert!(
            world.bag(PLAYER).first_of_item(BLADE).is_none(),
            "{label}: the item is gone"
        );
        assert_eq!(
            known_skill_level(&world, PLAYER, ACTIVE),
            None,
            "{label}: and so is the option it granted"
        );
    }
}

#[test]
fn a_multisell_consuming_a_worn_ingredient_takes_its_option_back() {
    use data::model::components::commerce::{ActiveMultisell, PreparedRow};
    const LIST_ID: i32 = 990_501;

    let (mut world, _rx) = wearing_the_active();
    world.bag_mut(PLAYER).set_item_enchant(BLADE_OID, 1);

    let mut list = test_multisell(LIST_ID, -1, &[(&[(BLADE, 1)], (57, 1))]);
    list.entries[0].ingredients[0].enchant_level = 1;
    world.data.multisells.insert_for_test(list);
    world.objects.add_components(
        &PLAYER,
        ActiveMultisell {
            list_id: LIST_ID,
            npc_oid: 0,
            tax_rate: 0.0,
            rows: vec![PreparedRow::default()],
        },
    );

    multisell::handle_multi_sell_choose(&mut world, CID, &multisell_choose_body(LIST_ID, 1, 1));

    assert!(
        world.bag(PLAYER).first_of_item(BLADE).is_none(),
        "the worn ingredient was consumed"
    );
    assert_eq!(
        known_skill_level(&world, PLAYER, ACTIVE),
        None,
        "and its option went with it"
    );
}

#[test]
fn admin_augment_sets_one_option_and_applies_it() {
    let (mut world, ..) = augment_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_player_access(&mut world, CID, PLAYER, 100);
    world.id_pool = 0x4200_0000..0x4200_0100;
    for id in [4002, 4003] {
        world.data.options.insert_for_test(OptionEntry {
            id,
            ..Default::default()
        });
    }
    world.data.options.insert_for_test(active_option(4001));
    equip_augmented(&mut world, [4002, 4003]);
    let options = |w: &World| {
        let i = *w.bag(PLAYER).by_object_id(BLADE_OID).unwrap();
        (i.augment_option1, i.augment_option2, i.augment_mineral)
    };

    let augment = |world: &mut World, args: &str| {
        gm(world, CID, &format!("augment {args}"));
        let yes = dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0);
        send(world, CID, cop::DLG_ANSWER, yes);
    };
    augment(&mut world, "601 1 4001");
    assert_eq!(options(&world), (4001, 4003, 0), "slot 1 set, slot 2 kept");
    assert_eq!(
        granted(&world),
        Some(1),
        "the new option's skill is granted without a re-equip"
    );

    augment(&mut world, "601 2 4002");
    assert_eq!(options(&world), (4001, 4002, 0), "slot 2");

    drain(&mut rx);
    augment(&mut world, "601 1 777777");
    assert_eq!(options(&world), (4001, 4002, 0), "unknown option refused");
    augment(&mut world, "999 1 4001");
    let texts: Vec<String> = drain(&mut rx)
        .iter()
        .filter_map(|p| sysmsg_text(p))
        .collect();
    assert!(
        texts.iter().any(|t| t == "No option with id 777777"),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "No equipped item with id 999"),
        "{texts:?}"
    );
}
