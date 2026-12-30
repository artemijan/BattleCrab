//! Nobless (G17 slice 1) — `//setnoble`, the noble skill tree, and the
//! noblesse-gated content it unlocks.

use super::*;

const PLAYER: i32 = 2001;
const CID: u32 = 1;

/// Register a two-skill noble tree so the grant/remove is observable without
/// depending on the datapack.
fn noble_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world
        .data
        .skill_trees
        .set_noble_skills_for_test(vec![(1323, 1), (326, 1)]);
    (world, db, l)
}

// ---------------------------------------------------------------------------

#[test]
fn setnoble_grants_the_noble_skill_tree_and_takes_it_back() {
    let (mut world, _db, _l) = noble_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    for noble in [true, false] {
        crate::game_loop::admin::hero::set_noble(&mut world, PLAYER, noble);
        assert_eq!(player(&world, PLAYER).is_noble, noble);
        // Noblesse Blessing and Build Advanced Headquarters.
        for skill in [1323, 326] {
            assert_eq!(knows(&world, skill, PLAYER), noble, "{skill}");
        }
    }
}

#[test]
fn nobless_survives_a_class_that_is_not_the_base_class() {
    // Unlike hero status, Java does NOT gate `setNoble` on being on the base
    // class — nobless belongs to the character, so a subclass keeps it.
    let (mut world, _db, _l) = noble_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    {
        let p = world.player_mut(PLAYER);
        p.class_id = 10; // away from base_class_id
    }

    crate::game_loop::admin::hero::set_noble(&mut world, PLAYER, true);

    assert!(player(&world, PLAYER).is_noble);
    assert!(
        knows(&world, 1323, PLAYER),
        "granted regardless of the active class"
    );
}

#[test]
fn nobless_is_written_to_the_save() {
    // Without this the flag is lost on restart — `characters.nobless` is read
    // at load but was never part of the UPDATE.
    let (mut world, mut db, _l) = noble_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    crate::game_loop::admin::hero::set_noble(&mut world, PLAYER, true);
    let _ = drain_db(&mut db);

    save_all_players(&mut world);

    let cmds = drain_db(&mut db);
    let saved = cmds.iter().find_map(|c| match c {
        db::DbCommand::StorePlayer { save } => Some(save.base.noble),
        _ => None,
    });
    assert_eq!(saved, Some(true), "the nobless flag must reach the DB");
}
