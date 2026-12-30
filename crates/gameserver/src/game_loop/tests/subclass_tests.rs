//! Subclasses (G17 slice 2) — `addSubClass` / `setActiveClass`.

use super::*;

use crate::game_loop::character::subclass::{AddError, add_subclass, set_active_class};
use data::model::Player;

const PLAYER: i32 = 2001;
const CID: u32 = 1;

fn sub_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    // A handful of extra class templates so `add_subclass` has real targets.
    let base = world.data.player_templates.get(0).unwrap().clone();
    let mut all = vec![base.clone()];
    for id in 1..=6 {
        let mut t = base.clone();
        t.class_id = id;
        all.push(t);
    }
    world.data.player_templates = data::PlayerTemplateData::from_vec(all).into();
    (world, db, l)
}

fn p(world: &World) -> &Player {
    world.player(PLAYER)
}

// ---------------------------------------------------------------------------

#[test]
fn adding_a_subclass_takes_the_first_slot_at_the_base_level() {
    let (mut world, mut db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let start = world.cfg.character.base_subclass_level;
    drain_db(&mut db);

    let index = add_subclass(&mut world, PLAYER, 3).expect("added");

    assert_eq!(index, 1, "slots are dense, starting at 1");
    let sub = p(&world).subclasses[0];
    assert_eq!(sub.class_id, 3);
    assert_eq!(sub.level, start, "a subclass starts at 40");
    assert_eq!(p(&world).class_index, 0, "adding does not switch to it");
    assert!(
        drain_db(&mut db).iter().any(|c| matches!(
            c,
            db::DbCommand::StoreSubClass { class_id: 3, class_index: 1, level, .. }
                if *level == start
        )),
        "the new slot must reach the DB"
    );
}

#[test]
fn what_cannot_be_taken_as_a_subclass() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.character.max_subclass = 2;
    let base = p(&world).base_class_id;
    let add = |world: &mut World, class, index| add_subclass_at(world, PLAYER, class, index, false);

    let already = Err(AddError::AlreadyHave);
    assert_eq!(add(&mut world, base, 1), already, "the base class");
    let unknown = Err(AddError::UnknownClass);
    assert_eq!(add(&mut world, 9999, 1), unknown);
    let full = Err(AddError::SlotsFull);
    assert_eq!(add(&mut world, 3, 0), full, "index 0 is the base's");

    add(&mut world, 3, 2).unwrap();
    assert_eq!(add(&mut world, 3, 1), already, "a class twice");
    assert_eq!(add(&mut world, 4, 2), full, "a taken index");

    // `MaxSubclass` slots, and no more by either way.
    assert_eq!(add_subclass(&mut world, PLAYER, 4), Ok(1));
    assert_eq!(add(&mut world, 5, 3), full);
    assert_eq!(
        add_subclass(&mut world, PLAYER, 5),
        Err(AddError::SlotsFull)
    );
}

/// Every class keeps its own level: base, to a subclass, on to another and all
/// the way back.
#[test]
fn a_switch_swaps_class_and_level_and_banks_the_old_ones() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let base_class = p(&world).base_class_id;
    let start = world.cfg.character.base_subclass_level;
    // Put the base class on a distinctive level.
    crate::game_loop::death::set_level(&mut world, PLAYER, 7);
    let base_level = p(&world).level;
    assert_ne!(base_level, start);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    add_subclass(&mut world, PLAYER, 4).unwrap();
    let playing = |world: &World| {
        let p = p(world);
        (p.class_index, p.class_id, p.level)
    };

    assert!(set_active_class(&mut world, PLAYER, 1));
    assert_eq!(playing(&world), (1, 3, start), "onto the subclass");

    // Level it up while it is active.
    crate::game_loop::death::set_level(&mut world, PLAYER, 45);
    set_active_class(&mut world, PLAYER, 2);
    assert_eq!(playing(&world), (2, 4, start), "onto the second");
    set_active_class(&mut world, PLAYER, 1);
    assert_eq!(playing(&world), (1, 3, 45), "slot 1 kept its own level");
    set_active_class(&mut world, PLAYER, 0);
    assert_eq!(playing(&world), (0, base_class, base_level), "back");
}

#[test]
fn a_switch_to_no_slot_or_to_the_active_one_is_refused() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    for index in [3, 0] {
        assert!(!set_active_class(&mut world, PLAYER, index), "to {index}");
        assert_eq!(p(&world).class_index, 0, "the active class is untouched");
    }
}

// ---------------------------------------------------------------------------
// Per-class-index skill books (slice 3).

use data::model::components::skills::SkillBook;

/// Put a skill in the book that the class tree would never grant, standing in
/// for one learned by hand from a trainer.
fn learn_by_hand(world: &mut World, skill_id: i32) {
    world.comp_mut::<SkillBook>(PLAYER).0.insert(skill_id, 3);
}

/// Before per-index books, a switch re-derived only the auto-granted tree, so
/// anything learned by hand vanished.
#[test]
fn each_slot_keeps_its_own_hand_learned_skills() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    add_subclass(&mut world, PLAYER, 4).unwrap();
    const LEARNED: [i32; 3] = [7777, 8001, 8002];
    for slot in [0, 1, 2] {
        set_active_class(&mut world, PLAYER, slot);
        learn_by_hand(&mut world, LEARNED[slot as usize]);
    }

    for slot in [1, 0, 2] {
        set_active_class(&mut world, PLAYER, slot);
        for (owner, skill) in LEARNED.into_iter().enumerate() {
            assert_eq!(
                knows(&world, skill, PLAYER),
                owner == slot as usize,
                "slot {owner}'s skill while on slot {slot}"
            );
        }
    }
}

/// `//setskill`'s grant is never stored, so a class switch drops it: the
/// outgoing book is put back and the session entry forgotten.
#[test]
fn a_class_switch_drops_the_setskill_grants() {
    use data::model::components::skills::AdminSessionSkills;
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    // As `//setskill 7777 2` and `//setskill 7778 5` over a known level 1.
    let book = &mut world.comp_mut::<SkillBook>(PLAYER).0;
    book.insert(7777, 2);
    book.insert(7778, 5);
    let mut session = AdminSessionSkills::default();
    session.0.insert(7777, (2, None));
    session.0.insert(7778, (5, Some(1)));
    world.objects.add_components(&PLAYER, session);

    assert!(set_active_class(&mut world, PLAYER, 1));
    assert!(!world.objects.has_component::<AdminSessionSkills>(&PLAYER));
    set_active_class(&mut world, PLAYER, 0);
    let book = &world.comp::<SkillBook>(PLAYER).0;
    assert_eq!(book.get(&7777), None, "a skill the GM added is gone");
    assert_eq!(
        book.get(&7778),
        Some(&1),
        "a raised one is back to its level"
    );
}

// ---------------------------------------------------------------------------
// Per-class-index hennas and shortcuts (slice 4).

use data::model::components::player::Shortcuts;
use data::model::components::skills::HennaSlots;

/// Wear `dye` in `slot`, registering it as a plain permanent dye first:
/// `restoreHenna` files only dyes `HennaData` knows.
fn set_henna(world: &mut World, slot: usize, dye: i32) {
    world.data.hennas.insert_for_test(data::henna_data::Henna {
        dye_id: dye,
        dye_item_id: 0,
        str_: 0,
        con: 0,
        dex: 0,
        int_: 0,
        men: 0,
        wit: 0,
        luc: 0,
        cha: 0,
        wear_count: 0,
        wear_fee: 0,
        cancel_count: 0,
        cancel_fee: 0,
        wear_classes: Vec::new(),
        duration: -1,
        is_premium: false,
        skills: Vec::new(),
    });
    world.comp_mut::<HennaSlots>(PLAYER).0[slot] = Some(dye);
}

fn henna(world: &World, slot: usize) -> Option<i32> {
    world.comp::<HennaSlots>(PLAYER).0[slot]
}

fn add_shortcut(world: &mut World, slot: i32, id: i32) {
    let sc = Shortcut {
        slot,
        page: 0,
        kind: ShortcutType::Skill,
        id,
        level: 1,
        sub_level: 0,
        character_type: 1,
        shared_reuse_group: -1,
    };
    world.comp_mut::<Shortcuts>(PLAYER).0.insert(slot, sc);
}

fn shortcut_ids(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Shortcuts>(&PLAYER)
        .map(|s| s.0.values().map(|sc| sc.id).collect())
        .unwrap_or_default()
}

/// Java clears `_henna` and calls `restoreHenna()` inside `setActiveClass`:
/// dyes belong to the class you painted them on. The shortcut bar and the
/// vitality pool are each slot's own too.
#[test]
fn each_slot_keeps_its_own_dyes_shortcuts_and_vitality() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    let state = |world: &World| {
        (
            henna(world, 0),
            shortcut_ids(world),
            p(world).vitality_points,
        )
    };
    set_henna(&mut world, 0, 111);
    add_shortcut(&mut world, 1, 1001);
    world.player_mut(PLAYER).vitality_points = 1000;
    let base = state(&world);
    assert_eq!((base.0, base.2), (Some(111), 1000));
    assert!(base.1.contains(&1001));

    set_active_class(&mut world, PLAYER, 1);
    let (dye, bar, vitality) = state(&world);
    assert_eq!(dye, None, "the subclass starts with bare slots");
    assert!(!bar.contains(&1001), "it has its own bar");
    assert_eq!(vitality, data::model::MAX_VITALITY_POINTS, "a full pool");
    set_henna(&mut world, 0, 222);
    add_shortcut(&mut world, 1, 2002);
    world.player_mut(PLAYER).vitality_points = 5;
    let sub = state(&world);

    set_active_class(&mut world, PLAYER, 0);
    assert_eq!(state(&world), base, "the base class's came back");
    set_active_class(&mut world, PLAYER, 1);
    assert_eq!(state(&world), sub, "and the subclass's");
}

// ---------------------------------------------------------------------------
// Occupation change (slice 6).

use crate::game_loop::character::subclass::set_class_id;

#[test]
fn a_class_change_on_the_base_slot_moves_the_base_class() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    assert!(set_class_id(&mut world, PLAYER, 5));

    assert_eq!(p(&world).class_id, 5);
    assert_eq!(
        p(&world).base_class_id,
        5,
        "advancing on the base slot changes what you are"
    );
}

/// `//setclass` set `base_class_id` unconditionally, so advancing while on a
/// subclass rewrote the character's base class. Java updates only that slot,
/// which keeps its new class across a switch.
#[test]
fn a_class_change_on_a_subclass_leaves_the_base_class_alone() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let base = p(&world).base_class_id;
    add_subclass(&mut world, PLAYER, 3).unwrap();
    set_active_class(&mut world, PLAYER, 1);

    assert!(set_class_id(&mut world, PLAYER, 5));
    assert_eq!(p(&world).class_id, 5, "the active class advanced");
    assert_eq!(
        p(&world).base_class_id,
        base,
        "the BASE class must not move"
    );
    let slot = p(&world).subclasses.iter().find(|s| s.class_index == 1);
    assert_eq!(slot.unwrap().class_id, 5, "the slot records the new class");

    set_active_class(&mut world, PLAYER, 0);
    assert_eq!(p(&world).class_id, base);
    set_active_class(&mut world, PLAYER, 1);
    assert_eq!(p(&world).class_id, 5, "the advanced slot kept its class");
}

#[test]
fn an_unknown_class_is_rejected() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let before = p(&world).class_id;

    assert!(!set_class_id(&mut world, PLAYER, 9999));

    assert_eq!(p(&world).class_id, before, "nothing moved");
}

#[test]
fn a_class_change_broadcasts_the_visual_effect() {
    // Java: broadcastPacket(new MagicSkillUse(this, 5103, 1, 0, 0)).
    let (mut world, _db, _l) = sub_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _ = drain(&mut out);

    set_class_id(&mut world, PLAYER, 5);

    let packets = drain(&mut out);
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::MAGIC_SKILL_USE)),
        "onlookers (and the player) should see the class-change flash"
    );
}

// ---------------------------------------------------------------------------
// Skill cooldowns across a class switch (slice 7).

fn arm_long_reuse(world: &mut World, skill_id: i32) {
    let reuse = model::SkillReuse {
        skill_level: 1,
        until_tick: world.tick + 100_000,
        total_ms: 600_000,
    };
    arm_reuse(world, PLAYER, skill_id, reuse);
}

#[test]
fn a_class_switch_clears_skill_cooldowns() {
    // Java `setActiveClass` calls `resetTimeStamps()`. Without it a player
    // could park a long reuse on one class and sit it out on another.
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    arm_long_reuse(&mut world, 1234);

    set_active_class(&mut world, PLAYER, 1);

    assert!(
        world.comp::<Reuses>(PLAYER).0.is_empty(),
        "cooldowns are wiped on a class switch, not carried or banked"
    );
}

/// `ExSubjobInfo` carries the character's class list: the **base class first**,
/// then one row per subclass, each with its type (0 base, 1 dual, 2 sub). The
/// count was hard-coded to 0 — which predates G17 landing subclasses — so the
/// client's class list was always empty, even for a character with no
/// subclasses at all (the base row is never optional).
#[test]
fn ex_subjob_info_lists_the_base_class_and_subclasses() {
    use commons::network::PacketReader;
    use data::model::SubClass;

    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);

    /// The `(index, class, level, type)` rows, which must end the packet.
    fn rows(world: &World) -> Vec<(i32, i32, i32, u8)> {
        let pkt =
            network::enter_world::ex_subjob_info(p(world), network::enter_world::SUBJOB_NO_CHANGES);
        let mut r = PacketReader::new(&pkt[3..]);
        r.read_u8().unwrap(); // what changed
        assert_eq!(r.read_i32(), Some(p(world).class_id));
        assert_eq!(r.read_i32(), Some(p(world).race));
        let count = r.read_i32().unwrap();
        let rows = (0..count)
            .map(|_| {
                (
                    r.read_i32().unwrap(),
                    r.read_i32().unwrap(),
                    r.read_i32().unwrap(),
                    r.read_u8().unwrap(),
                )
            })
            .collect();
        assert_eq!(r.read_u8(), None, "nothing after the rows");
        rows
    }

    assert_eq!(rows(&world), [(0, 0, 5, 0)], "the base class alone");

    let sub = |class_index, class_id, level, dual| SubClass {
        class_id,
        class_index,
        level,
        exp: 0,
        sp: 0,
        vitality_points: 0,
        dual,
    };
    world.player_mut(PLAYER).subclasses = vec![sub(1, 20, 55, false), sub(2, 30, 60, true)];
    assert_eq!(rows(&world), [(0, 0, 5, 0), (1, 20, 55, 2), (2, 30, 60, 1)]);
}

/// `modifySubClass` (village-master cases 3/6/7): the slot is wiped — its
/// banked skills/hennas/shortcuts included, plus the DB rows — the new class
/// lands in the freed index, and the player is switched onto it. Java's
/// documented sharp edge holds: the old subclass is gone even when the
/// replacement fails, and the player reverts to base.
#[test]
fn modify_subclass_wipes_the_slot_and_replaces_it() {
    use crate::game_loop::character::subclass::modify_subclass;
    let (mut world, mut db_rx, _l) = sub_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    // Bank something under index 1 so the wipe is observable.
    {
        let p = world.player_mut(PLAYER);
        p.hennas_by_index.insert(1, vec![(1, 42)]);
        p.skills_by_index.insert(1, vec![(56, 1, 0)]);
    }
    drain_db(&mut db_rx);

    assert!(modify_subclass(&mut world, PLAYER, 1, 4, false), "replaced");
    let pl = p(&world);
    assert_eq!(pl.subclasses.len(), 1, "still one slot");
    assert_eq!(pl.subclasses[0].class_id, 4, "the new class holds it");
    assert_eq!(pl.subclasses[0].class_index, 1, "in the freed index");
    assert_eq!(pl.class_index, 1, "and the player switched onto it");
    assert!(
        !pl.hennas_by_index.contains_key(&1) || pl.hennas_by_index[&1].is_empty(),
        "the old slot's banked hennas are gone"
    );
    assert!(
        pl.skills_by_index.get(&1).is_none_or(|v| v.is_empty()),
        "…and its banked skills"
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::WipeSubclassSlot { class_index: 1, .. })),
        "the slot's DB rows are wiped"
    );

    // Replacing with an unknown class still costs the slot (Java's warning).
    assert!(
        !modify_subclass(&mut world, PLAYER, 1, 9999, false),
        "refused"
    );
    let pl = p(&world);
    assert!(pl.subclasses.is_empty(), "the slot is gone even on failure");
    assert_eq!(pl.class_index, 0, "reverted to the base class");
}

// ---------------------------------------------------------------------------
// `ClassChange` — the class panel's Class Change skills (1566–1569).

fn class_change(world: &mut World, index: i32) {
    let skill = dist::skills().get(1566 + index, 1).unwrap().clone();
    crate::game_loop::skills::effects::apply_skill_effects(world, PLAYER, PLAYER, &skill);
    // `ClassChange.instant` schedules the switch 500 ms out.
    advance_world(world, 6);
}

fn crisis_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = sub_world();
    let rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let crisis = dist::skills().get(1570, 1).unwrap().clone();
    world.data.skill_data.insert_for_test(crisis);
    let index = add_subclass(&mut world, PLAYER, 3).unwrap();
    (world, rx, index)
}

/// The skill switches slots, reports both classes and lays on Identity Crisis.
#[test]
fn the_class_change_skill_switches_and_reports() {
    let (mut world, mut rx, index) = crisis_world();
    let base = p(&world).class_id;
    drain(&mut rx);
    class_change(&mut world, index);
    assert_eq!(p(&world).class_index, index);
    assert_eq!(p(&world).class_id, 3);
    let out = drain(&mut rx);
    let sm = out
        .iter()
        .find(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_HAVE_SUCCESSFULLY_SWITCHED_S1_TO_S2
        })
        .expect("SM 1270");
    // id, count 2, then (type 15, short class id) twice.
    assert_eq!(&sm[3..], &[2, 15, base as u8, 0, 15, 3, 0]);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::EX && p[1..3] == [0xEA, 0] && p[3] == 2),
        "ExSubjobInfo CLASS_CHANGED"
    );
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 1570
    ));
}

/// Under Identity Crisis the next switch is refused.
#[test]
fn identity_crisis_blocks_the_next_switch() {
    let (mut world, _rx, index) = crisis_world();
    class_change(&mut world, index);
    class_change(&mut world, 0);
    assert_eq!(p(&world).class_index, index);
}

/// The client casts the Class Change skills without anyone knowing them.
#[test]
fn an_unlearned_class_change_skill_can_be_cast() {
    let (mut world, mut rx, _) = crisis_world();
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(1567, 1).unwrap().clone());
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, CID, &magic_skill_use_body(1567, false));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE),
        "the cast starts"
    );
}

// ---------------------------------------------------------------------------
// Dual class and per-slot progress (R1a).

use crate::game_loop::character::subclass::{add_subclass_at, modify_subclass};

/// Java `storeCharBase` writes the base class's level and exp
/// (`getBaseLevel`/`getBaseExp`) and `storeCharSub` the active slot's. The
/// port wrote the subclass's progress into the `characters` row and the slot
/// only on a switch. The save has the active slot's book and reuses under its
/// own index, and the base slot's banked book, dyes and shortcuts beside it.
#[test]
fn a_save_on_a_subclass_carries_every_slot() {
    let (mut world, mut db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    learn_by_hand(&mut world, 7777);
    set_henna(&mut world, 0, 111);
    add_shortcut(&mut world, 1, 1001);
    let (base_level, base_exp) = (p(&world).level, p(&world).exp);
    add_subclass(&mut world, PLAYER, 3).unwrap();
    set_active_class(&mut world, PLAYER, 1);
    learn_by_hand(&mut world, 8001);
    arm_long_reuse(&mut world, 1234);
    let pl = world.player_mut(PLAYER);
    pl.level = 52;
    pl.exp = 123_456_789;
    pl.vitality_points = 777;
    drain_db(&mut db);

    save_all_players(&mut world);
    let save = expect_store_player(&mut db);

    assert_eq!(save.base.level, base_level, "the base row's own level");
    assert_eq!(save.base.exp, base_exp);
    let slot = save.subclasses.iter().find(|s| s.class_index == 1).unwrap();
    assert_eq!(
        (slot.level, slot.exp, slot.vitality_points),
        (52, 123_456_789, 777)
    );

    // The active slot's: index 1, not 0.
    assert_eq!(save.class_index, 1);
    assert!(save.skills.contains(&(8001, 3, 0)), "its book");
    assert!(!save.skills.iter().any(|s| s.0 == 7777));
    let reuses: Vec<i32> = save.skill_reuses.iter().map(|r| r.reuse_key).collect();
    assert_eq!(reuses, [1234], "its cooldown");

    // The base slot's, banked.
    assert!(save.skills_by_index[&0].contains(&(7777, 3, 0)));
    let dyes: Vec<i32> = save.hennas_by_index[&0].iter().map(|h| h.1).collect();
    assert_eq!(dyes, [111]);
    let bar = &save.shortcuts_by_index[&0];
    assert!(bar.iter().any(|s| (s.slot, s.id) == (1, 1001)));
}

/// `addSubClass(…, true)`: the dual class starts at `BaseDualclassLevel` and
/// is not held to `MaxSubclassLevel`.
#[test]
fn a_dual_class_starts_at_the_dual_level_and_reports_as_dual() {
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass_at(&mut world, PLAYER, 3, 1, true).unwrap();
    assert!(p(&world).has_dual_class());
    assert!(!p(&world).is_dual_class_active());
    assert_eq!(
        p(&world).subclasses[0].level,
        world.cfg.character.base_dualclass_level
    );
    set_active_class(&mut world, PLAYER, 1);
    assert!(p(&world).is_dual_class_active());

    let info =
        network::enter_world::ex_subjob_info(p(&world), network::enter_world::SUBJOB_NO_CHANGES);
    // header 3 + type 1 + class 4 + race 4 + count 4, base row 13, then the
    // slot's index, class, level and its type byte.
    assert_eq!(
        info[3 + 1 + 4 + 4 + 4 + 13 + 12],
        1,
        "SubclassType.DUALCLASS"
    );
}

/// `modifySubClass` keeps the index, and a dual slot takes its ability points
/// and revelation skills with it.
#[test]
fn modifying_a_dual_class_drops_its_ability_points_and_revelations() {
    use crate::game_loop::character::subclass as sc;
    use data::model::components::player::PlayerVariables;
    let (mut world, _db, _l) = sub_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_subclass_at(&mut world, PLAYER, 3, 2, true).unwrap();
    {
        let vars = world.comp_mut::<PlayerVariables>(PLAYER);
        vars.set_int(sc::ABILITY_POINTS_DUAL_CLASS, 4);
        vars.set_int(
            data::model::components::player::ABILITY_POINTS_USED_DUAL_CLASS,
            2,
        );
        vars.set_int(sc::REVELATION_SKILL_1_DUAL_CLASS, 8001);
    }
    learn_by_hand(&mut world, 8001);

    assert!(modify_subclass(&mut world, PLAYER, 2, 4, true));
    let vars = world.comp::<PlayerVariables>(PLAYER);
    assert_eq!(vars.get_int(sc::ABILITY_POINTS_DUAL_CLASS, -1), -1);
    assert_eq!(
        vars.get_int(
            data::model::components::player::ABILITY_POINTS_USED_DUAL_CLASS,
            -1
        ),
        -1
    );
    assert_eq!(p(&world).class_index, 2, "the replacement keeps the index");
    assert!(p(&world).is_dual_class_active());
    assert!(
        !world.comp::<SkillBook>(PLAYER).0.contains_key(&8001),
        "the revelation skill is gone"
    );
}
