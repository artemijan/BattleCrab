use super::*;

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
    data::dist::with_datapack_files(&pages, |root| {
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

        let out = link(&mut world, "teleporter/30006.htm");
        assert_eq!(html(&out), "", "no teleporter targeted");
        add_test_npc(&mut world, NPC_OID + 1, 30006, "Teleporter", 5, 100, 0, 0);
        handle_action(&mut world, 1, &action_body(NPC_OID + 1, 0));
        let out = link(&mut world, "teleporter/30006.htm");
        assert_eq!(html(&out), "<html>teleports</html>");

        let out = link(&mut world, "merchant/30001.htm");
        assert_eq!(html(&out), "", "not in the whitelist");

        let out = link(&mut world, "../html/common/crafting_01.htm");
        assert!(out.is_empty(), "no answer at all");
    });
}

#[test]
fn stored_cp_is_restored_on_login() {
    let (mut world, ..) = test_world();
    // The stock test template has no CP table, so max CP would be 0 and the
    // assertions would pass vacuously.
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

    chr.cur_cp = 10_000.0;
    let bundle = Player::from_char(&world.data, &chr);
    assert!(
        (bundle.player_vitals.cur_cp - f64::from(bundle.player_vitals.max_cp)).abs() < 1.0,
        "over-max curCp is clamped, got {} vs max {}",
        bundle.player_vitals.cur_cp,
        bundle.player_vitals.max_cp
    );
}
