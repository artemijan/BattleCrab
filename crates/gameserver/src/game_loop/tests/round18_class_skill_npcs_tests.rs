//! Round 18 parity: the class and skill NPCs (Healer Trainer, Monk of Chaos,
//! Trandon) and Harnak Underground Ruins' seals.

use super::*;
use data::model::components::player::{LastFolkNpc, Shortcuts};
use data::model::shortcut::{Shortcut, ShortcutType};

const PLAYER: i32 = 7801;
const SPOT: (i32, i32, i32) = (-114500, 255000, -1440);
const HUMAN: i32 = 0;
const ADENA: i32 = 57;

fn npc_world(level: i32, class: i32, npc_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, level, HUMAN, class);
    let npc =
        game_loop::npc::spawn::spawn_npc_at(&mut world, npc_id, SPOT.0 + 50, SPOT.1, SPOT.2, 0)
            .unwrap();
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    (world, rx, npc)
}

/// `skill` in the book at `level`, with a shortcut on the panel.
fn teach_with_shortcut(world: &mut World, skills: &[(i32, i32)]) {
    let mut panel = Shortcuts::default();
    for (slot, &(id, level)) in skills.iter().enumerate() {
        world
            .objects
            .get_component_mut::<SkillBook>(&PLAYER)
            .unwrap()
            .0
            .insert(id, level);
        let sc = Shortcut {
            slot: slot as i32,
            page: 0,
            kind: ShortcutType::Skill,
            id,
            level,
            sub_level: 0,
            character_type: 1,
            shared_reuse_group: -1,
        };
        panel.0.insert(sc.client_slot(), sc);
    }
    world.objects.add_components(&PLAYER, panel);
}

fn knows(world: &World, id: i32) -> bool {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .contains_key(&id)
}

fn no_shortcuts(world: &World) -> bool {
    world
        .objects
        .get_component::<Shortcuts>(&PLAYER)
        .unwrap()
        .0
        .is_empty()
}

/// The Healer Trainer's cleanse takes a transfer skill off as
/// `removeSkill` does: its shortcut goes too, its book refunded once.
#[test]
fn healer_cleanse_removes_the_transfer_skill_and_its_shortcut() {
    const CARDINAL: i32 = 97;
    const BLESSED_BLOOD: i32 = 1531;
    const CARDINAL_BOOK: i32 = 15307;
    let (mut world, _rx, trainer) = npc_world(85, CARDINAL, 30022);
    teach_with_shortcut(&mut world, &[(BLESSED_BLOOD, 7)]);
    give_item(&mut world, PLAYER, 990_100, ADENA, 10_000_000);

    event(&mut world, trainer, "HealerTrainer", "SkillTransferCleanse");

    assert!(!knows(&world, BLESSED_BLOOD));
    assert!(no_shortcuts(&world), "the shortcut goes with the skill");
    assert_eq!(item_count(&world, PLAYER, CARDINAL_BOOK), 1, "refunded");
    assert_eq!(item_count(&world, PLAYER, ADENA), 0, "the fee");
}

/// The Monk of Chaos's cancel removes the revelations with `removeSkill`:
/// their shortcuts go too.
#[test]
fn monk_cancel_removes_the_revelations_and_their_shortcuts() {
    const SIGEL_PHOENIX_KNIGHT: i32 = 148;
    const UNBIND: i32 = 1904;
    const PREVISION: i32 = 1907;
    let (mut world, _rx, monk) = npc_world(85, SIGEL_PHOENIX_KNIGHT, 33880);
    teach_with_shortcut(&mut world, &[(UNBIND, 1), (PREVISION, 1)]);
    game_loop::helpers::set_player_var(&mut world, PLAYER, "RevelationSkill1", UNBIND.to_string());
    game_loop::helpers::set_player_var(
        &mut world,
        PLAYER,
        "RevelationSkill2",
        PREVISION.to_string(),
    );
    give_item(&mut world, PLAYER, 990_101, ADENA, 100_000_000);

    event(&mut world, monk, "MonkOfChaos", "CancelRevelationSkills");

    assert!(!knows(&world, UNBIND));
    assert!(!knows(&world, PREVISION));
    assert!(no_shortcuts(&world));
    assert_eq!(item_count(&world, PLAYER, 37374), 2, "a pomander each");
}

/// Trandon's reset takes a listed certification skill off whatever its
/// level in the book (`removeSkill` goes by id), with its shortcut.
#[test]
fn trandon_reset_removes_the_certification_skill_by_id() {
    const PHOENIX_KNIGHT: i32 = 90;
    const GLADIATOR: i32 = 2;
    const SUB_PATK: i32 = 1956;
    let (mut world, _rx, trandon) = npc_world(85, PHOENIX_KNIGHT, 33490);
    game_loop::character::subclass::add_subclass_at(&mut world, PLAYER, GLADIATOR, 1, false)
        .unwrap();
    game_loop::helpers::set_player_var(&mut world, PLAYER, "SubSkill-1-65", "true");
    // The list names level 1; the book holds level 2.
    game_loop::helpers::set_player_var(&mut world, PLAYER, "SubSkillList", "1956-1");
    teach_with_shortcut(&mut world, &[(SUB_PATK, 2)]);
    give_item(&mut world, PLAYER, 990_102, ADENA, 10_000_000);

    event(&mut world, trandon, "Trandon", "deleteSubSkill");

    assert!(!knows(&world, SUB_PATK));
    assert!(no_shortcuts(&world));
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "SubSkillList"),
        None
    );
}

mod harnak {
    use super::super::awakening_tests::{
        HARNAK, HARNAKS_WRAITH, HERMUNCUS, PLAYER, SEAL_CONTROL_DEVICE, at_the_wraith, cond,
        enter_harnak, event, started_at_cond_2, strike_at,
    };
    use super::super::*;

    /// The Wraith at half HP: the seals are out.
    fn seals_out() -> (World, UnboundedReceiver<bytes::Bytes>, i32, Vec<i32>) {
        let (mut world, rx) = started_at_cond_2();
        let id = enter_harnak(&mut world);
        advance_ticks(&mut world, 101);
        world.instances.set_status(id, 2);
        world.instances.set_var(
            id,
            "waveNpcId",
            i64::from(super::super::awakening_tests::KRAKIA_BATHUS),
        );
        let wraith = at_the_wraith(&mut world, id);
        for hp in [70.0, 55.0, 45.0] {
            strike_at(&mut world, wraith, hp);
        }
        advance_ticks(&mut world, 2);
        let seals = alive(&world, id, SEAL_CONTROL_DEVICE);
        assert_eq!(seals.len(), 2);
        (world, rx, id, seals)
    }

    /// J, fixed: a seal's first talk shows its release page, and releasing
    /// both frees Hermuncus (Q10338 cond 3).
    #[test]
    fn releasing_both_seals_frees_hermuncus() {
        let (mut world, mut rx, id, seals) = seals_out();
        drain(&mut rx);
        first_talk(&mut world, PLAYER, seals[0]);
        assert_eq!(
            served_html(&mut rx).unwrap_or_default(),
            dist_page(
                "data/scripts/instances/HarnakUndergroundRuins/33548.html",
                seals[0]
            )
        );
        for &seal in &seals {
            event(&mut world, seal, HARNAK, "activate_seal");
        }
        assert_eq!(cond(&world), Some(3));
        assert!(alive(&world, id, HARNAKS_WRAITH).is_empty(), "removeNpcs");
        advance_ticks(&mut world, 251);
        assert_eq!(alive(&world, id, HERMUNCUS).len(), 1);
    }

    /// J, fixed: each seal counts its own clock down, one step per line.
    #[test]
    fn each_seal_counts_its_clock_down() {
        let (mut world, _rx, _id, seals) = seals_out();
        let count = |world: &World, seal: i32| {
            world
                .objects
                .get_component::<data::model::npc::Npc>(&seal)
                .and_then(|n| n.vars.get("timerCount").copied())
                .unwrap_or(0)
        };
        advance_ticks(&mut world, 101);
        for &seal in &seals {
            assert_eq!(count(&world, seal), 1, "50 seconds said");
        }
        advance_ticks(&mut world, 100);
        for &seal in &seals {
            assert_eq!(count(&world, seal), 2, "40 seconds said");
        }
    }
}
