use super::*;

/// Run `run` on a throwaway datapack root (ending in `/`, as the loaders
/// expect) that holds `files`, each a path from the root and its text. `name`
/// keeps two tests' roots apart.
pub(super) fn with_datapack_root<T>(
    name: &str,
    files: &[(&str, &str)],
    run: impl FnOnce(&str) -> T,
) -> T {
    let root = std::env::temp_dir().join(format!("l2r_root_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let out = run(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(&root);
    out
}

/// The generic `Link <file>` bypass: whitelisted pages are served from
/// `data/html/` through a plain `NpcHtmlMessage` anchored at the last
/// clicked NPC; non-whitelisted or path-escaping requests answer an empty
/// html (Java's null content) or drop.
#[test]
fn link_bypass_serves_whitelisted_html_only() {
    let (mut world, ..) = quest_test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.objects.add_components(&3001, LastFolkNpc(NPC_OID));
    let pages = [
        (
            "data/html/common/crafting_01.htm",
            "<html>craft at %objectId%</html>",
        ),
        ("data/html/teleporter/30006.htm", "<html>teleports</html>"),
        ("data/html/merchant/30001.htm", "<html>not listed</html>"),
    ];
    with_datapack_root("link", &pages, |root| {
        world.data.root = root.to_string();
        let mut link = |world: &mut World, page: &str| {
            drain(&mut rx);
            handle_request_bypass_to_server(world, 1, &bypass_body(&format!("Link {page}")));
            drain(&mut rx)
        };
        let html = |out: &[Vec<u8>]| {
            out.iter()
                .find_map(|p| decode_npc_html(p))
                .expect("html window")
        };

        let out = link(&mut world, "common/crafting_01.htm");
        assert_eq!(html(&out), format!("<html>craft at {NPC_OID}</html>"));

        // A teleporter page needs a teleporter targeted.
        let out = link(&mut world, "teleporter/30006.htm");
        assert_eq!(html(&out), "", "no teleporter targeted");
        add_test_npc(&mut world, NPC_OID + 1, 30006, "Teleporter", 5, 100, 0, 0);
        handle_action(&mut world, 1, &action_body(NPC_OID + 1, 0));
        let out = link(&mut world, "teleporter/30006.htm");
        assert_eq!(html(&out), "<html>teleports</html>");

        // Non-whitelisted page: empty html window, not the file.
        let out = link(&mut world, "merchant/30001.htm");
        assert_eq!(html(&out), "", "not in the whitelist");

        // Path traversal: dropped outright.
        let out = link(&mut world, "../html/common/crafting_01.htm");
        assert!(out.is_empty(), "no answer at all");
    });
}

/// Stored CP survives a relog. Java `Player.restore` reads `curCp` next to
/// `curHp`/`curMp` and replays it through `setCurrentCp` (which clamps to the
/// freshly recomputed max) — the port used to hard-code `cur_cp: 0.0` at spawn,
/// so every login started at 0 CP and visibly regenerated back up.
#[test]
fn stored_cp_is_restored_on_login() {
    let (mut world, ..) = test_world();
    // The stock test template has no CP table at all, so max CP would be 0 and
    // both assertions below would hold vacuously. Give level 1 a real pool.
    let mut t = human_fighter_template();
    t.cp_table = vec![0.0; 90];
    t.cp_table[1] = 100.0;
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();

    let mut chr = dummy_char(3101, "Restored");
    chr.cur_cp = 42.0;
    let bundle = Player::from_char(&world.data, &chr);
    assert!(
        bundle.player_vitals.max_cp >= 100,
        "template CP pool is live, so the assertion below is not vacuous"
    );
    assert_eq!(
        bundle.player_vitals.cur_cp, 42.0,
        "stored curCp comes back on login"
    );

    // Java's `setCurrentCp` clamps to the max; max CP is recomputed from the
    // template, so a stale-high stored value must not survive it.
    chr.cur_cp = 10_000.0;
    let bundle = Player::from_char(&world.data, &chr);
    assert!(
        (bundle.player_vitals.cur_cp - f64::from(bundle.player_vitals.max_cp)).abs() < 1.0,
        "over-max curCp is clamped, got {} vs max {}",
        bundle.player_vitals.cur_cp,
        bundle.player_vitals.max_cp
    );
}
