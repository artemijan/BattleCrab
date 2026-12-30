//! G15.5 — the augment options' **skill** half: the active skills they grant
//! and the activation ("proc") skills they register.
//!
//! The stat half has worked since G15; these are the two things `Options.apply`
//! does that this port carried on the entry and never granted. On this dist
//! that is 1793 `<active_skill>` rows and 688 triggers (240 attack, 240
//! critical, 208 magic).

use super::*;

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
const MOB_ID: i32 = 48000;
const MOB_OID: i32 = NPC_OID;
/// The skill an option grants as an *active* (Mana Burn's shape).
const ACTIVE: i32 = 9910;
/// The skill an option's proc fires.
const PROC: i32 = 9911;

fn augment_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let mut t = data::npc_data::default_template(MOB_ID);
    t.type_name = "Monster".into();
    t.name = "Dummy".into();
    t.level = 5;
    t.base_hp_max = 5000.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);

    // Both skills are plain 60s buffs, so "did it land" is "is it up". The
    // proc is `TARGET`: it lands on whoever the bearer has selected.
    for id in [ACTIVE, PROC] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            name: format!("Aug{id}"),
            is_continuous: true,
            abnormal_time: 60,
            abnormal_type: format!("AUG{id}"),
            target_type: TargetType::Target,
            effects: vec![SkillEffect::StatModifier(Default::default())],
            ..Default::default()
        });
    }
    (world, db, l)
}

/// The bearer selects the mob, as they would to swing at or cast on it — an
/// option proc resolves its own target from that selection.
fn select_mob(world: &mut World) {
    crate::game_loop::combat::target::set_ref(world, PLAYER, Some(MOB_OID));
}

/// An option granting one active skill.
fn active_option(id: i32) -> OptionEntry {
    OptionEntry {
        id,
        active_skills: vec![(ACTIVE, 1)],
        ..Default::default()
    }
}

/// An option registering one proc of `kind`. `chance` is Java's `Rnd.get(100) <
/// chance`, so 100.0 always fires and 0.0 never does — no forced rolls needed,
/// and the tests stay about the *routing* rather than the RNG.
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

/// An augmented weapon carrying `options`, in the player's bag.
fn give_augmented(world: &mut World, options: [i32; 2]) {
    let blade = gear(BLADE, ItemKind::Weapon, data::item_data::SLOT_R_HAND);
    world.data.item_data.insert_for_test(blade);
    give_item(world, PLAYER, BLADE_OID, BLADE, 1);
    let bag = world.bag_mut(PLAYER);
    bag.set_augmentation(BLADE_OID, 8723, options[0], options[1]);
}

/// Equip an augmented weapon carrying `options`, through the real item path.
fn equip_augmented(world: &mut World, options: [i32; 2]) {
    give_augmented(world, options);
    use_item(world, BLADE_OID);
}

/// The level at which a worn option grants [`ACTIVE`].
fn granted(world: &World) -> Option<i32> {
    let skills = world.objects.get_component::<OptionSkills>(&PLAYER)?;
    skills.0.get(&ACTIVE).copied()
}

/// A player wearing [`BLADE`], whose option grants [`ACTIVE`].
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

// ---------------------------------------------------------------------------
// Active skills
// ---------------------------------------------------------------------------

/// **The headline.** An augment's active skill is granted on equip, is
/// castable, and is taken back on unequip — and at no point does it enter the
/// persisted [`SkillBook`], because Java grants it with `store = false` and
/// this port writes the whole book to `character_skills`.
#[test]
fn an_augment_active_is_granted_castable_and_never_persisted() {
    // Castable: the cast path's known-skill lookup sees it (`known_skill_level`
    // in the set-up), or the skill sits on the bar and answers every click with
    // ActionFailed.
    let (mut world, _rx) = wearing_the_active();
    assert_eq!(granted(&world), Some(1), "granted into the transient set");
    assert!(
        !knows(&world, ACTIVE, PLAYER),
        "must never reach the persisted book — Java's addSkill(…, false)"
    );

    // Unequip: gone again.
    use_item(&mut world, BLADE_OID);
    assert_eq!(granted(&world), None, "taken back with the item");
    assert_eq!(known_skill_level(&world, PLAYER, ACTIVE), None);
}

/// A player's **own** trained level wins over an option granting the same
/// skill, so an item can never downgrade what they learned.
#[test]
fn the_skill_book_wins_over_an_option_granting_the_same_skill() {
    let (mut world, ..) = augment_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.comp_mut::<SkillBook>(PLAYER).0.insert(ACTIVE, 7);
    world.comp_mut::<OptionSkills>(PLAYER).0.insert(ACTIVE, 1);
    assert_eq!(known_skill_level(&world, PLAYER, ACTIVE), Some(7));
}

/// Java gets its augment bonuses back through `restoreCharData` re-running the
/// equip listeners. This port had no such replay, so an augmented weapon worn
/// *through* a relog contributed nothing — stats included — until it was
/// manually re-equipped.
#[test]
fn equipped_augments_are_reapplied_at_enter_world() {
    let (mut world, ..) = augment_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.data.options.insert_for_test(active_option(4001));
    // Straight into the paperdoll, as a restored character arrives: no equip
    // packet is ever sent, so only the enter-world replay can grant this.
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

// ---------------------------------------------------------------------------
// Activation (proc) skills
// ---------------------------------------------------------------------------

/// The player, with the mob 60 off.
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

/// `ATTACK` fires on an ordinary hit and **not** on a critical; `CRITICAL` is
/// the exact mirror. Java writes them as one `if` with that split, so getting it
/// wrong makes every crit fire the wrong proc.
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
        // End-to-end: the proc is registered by equipping a real augmented
        // weapon, so this covers `Options.apply`'s trigger half and the
        // auto-attack call site as well as the routing.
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

/// A 0-chance proc never fires — the roll is real, not bypassed.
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

/// The cast half: `MAGIC` fires on a magic cast, `ATTACK` on a physical one,
/// and a **static** skill (`magic_type = 2`) fires nothing — Java wraps the
/// whole block in `!skill.isStatic()`. `CRITICAL` belongs to the attack path
/// only: no cast fires it.
#[test]
fn cast_procs_split_magic_from_physical_and_skip_static() {
    for (kind, magic_type, expect) in [
        (OptionSkillType::Magic, 1, true),
        (OptionSkillType::Magic, 0, false),
        (OptionSkillType::Attack, 0, true),
        (OptionSkillType::Attack, 1, false),
        // Static: neither kind may fire.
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

/// A proc is `triggerCast(..., ignoreTargetType = false)`: the fired skill
/// resolves its **own** `targetType`. A `SELF` proc lands on the bearer though
/// the hit was on the mob, and a `TARGET` proc with nothing selected fires at
/// nobody.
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

/// Destroying a *worn* augmented item must take its options back with it. The
/// port's `remove_item` did none of the destroy protocol on its own, so the
/// wearer kept the option's stats and granted skills.
///
/// Driven once by the protocol itself, as `remove_item`'s doc comment
/// prescribes (snapshot `equipped_object_ids`, remove, intersect via
/// `unequipped_by_removal`, hand the result to
/// `finish_equipped_item_destroyed`), and once through
/// `items::destroy_item_by_id`, which `//destroy` calls.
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

/// A multisell that consumes a **worn** ingredient takes its options with it.
///
/// Reachable through an *enchanted* ingredient only: Java looks those up with
/// `getAllItemsByItemId(id, enchant)`, worn copies included, where a plain
/// ingredient is counted with `includeEquipped = false`. Here the row is
/// unpaired (`item_object_id: 0`) and the only +1 copy of the item is worn.
#[test]
fn a_multisell_consuming_a_worn_ingredient_takes_its_option_back() {
    use data::model::components::commerce::{ActiveMultisell, PreparedRow};
    use data::multisell_data::{Ingredient, MultisellEntry, MultisellList, Product};

    let (mut world, _rx) = wearing_the_active();
    world.bag_mut(PLAYER).set_item_enchant(BLADE_OID, 1);

    const LIST_ID: i32 = 990_501;
    world.data.multisells.insert_for_test(MultisellList {
        list_id: LIST_ID,
        is_chance_multisell: false,
        apply_taxes: false,
        maintain_enchantment: false,
        ingredient_multiplier: 1.0,
        product_multiplier: 1.0,
        entries: vec![MultisellEntry {
            ingredients: vec![Ingredient {
                id: BLADE,
                count: 1,
                enchant_level: 1,
                maintain: false,
            }],
            products: vec![Product {
                id: 57,
                count: 1,
                chance: None,
                enchant_level: 0,
            }],
            stackable: false,
        }],
        npcs_allowed: Some(rustc_hash::FxHashSet::from_iter([-1])),
    });
    // An *unpaired* row: the enchanted ingredient is looked up by id and
    // level, and the worn instance is the only copy.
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

/// `//augment <item id> <slot> <option>` swaps one option of a worn item and
/// keeps the other; the item goes off and back on around it, so the new
/// option's skill is live at once (F158 — Java only resends the item list).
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

    // `confirmDlg="true"` in AdminCommands.xml: every `//augment` asks first.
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
