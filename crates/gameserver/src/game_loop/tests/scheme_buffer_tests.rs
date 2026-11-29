//! The `SchemeBuffer` NPC (Thiago, 50008): its pages and bypasses, played
//! through the html it sends, as the client would.

use super::*;
use crate::game_loop::npc::scheme_buffer;
use crate::model::components::skills::Buffs;

const NPC_ID: i32 = 50008;
const NPC: i32 = 5_0008;
const PLAYER: i32 = 9_701;
const CID: u32 = 1;

fn world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, db_rx, _l) = test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    world.data.skill_data = dist::skills_owned();
    world.data.item_data = dist::items_owned();
    world.data.scheme_buffer = crate::data::SchemeBufferData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4A00_0000..0x4A00_0200;
    let mut t = crate::data::npc_data::default_template(NPC_ID);
    t.type_name = "SchemeBuffer".into();
    t.name = "Thiago".into();
    t.talkable = true;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC, NPC_ID, "SchemeBuffer", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    drain(&mut rx);
    (world, db_rx, rx)
}

fn talk(world: &mut World) {
    crate::game_loop::combat::target::show_chat_window(world, CID, NPC, 0);
}

fn click(world: &mut World, command: &str) {
    handle_request_bypass_to_server(world, CID, &bypass_body(&format!("npc_{NPC}_{command}")));
}

fn page(rx: &mut UnboundedReceiver<bytes::Bytes>) -> (String, Vec<String>) {
    let out = drain(rx);
    let html = out
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .next_back()
        .unwrap_or_default();
    let said = out.iter().filter_map(|p| system_message_text(p)).collect();
    (html, said)
}

fn has_buff(world: &World, oid: i32, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| x.skill_id == skill_id))
}

/// The main page, a category's list and a free cast from it.
#[test]
fn a_manual_buff_is_cast_from_the_list() {
    let (mut world, _db, mut rx) = world();
    talk(&mut world);
    let (main, _) = page(&mut rx);
    assert!(main.contains(&format!("npc_{NPC}_manual;Buffs;1;me")));

    click(&mut world, "manual;Buffs;1;me");
    let (list, _) = page(&mut rx);
    assert!(list.contains(&format!("npc_{NPC}_castbuff;1240;Buffs;1;me")));
    assert!(list.contains("Increases Accuracy."));
    assert!(list.contains(&format!("npc_{NPC}_manual;Buffs;2;me\">Next")));

    click(&mut world, "castbuff;1240;Buffs;1;me");
    assert!(has_buff(&world, PLAYER, 1240), "Guidance");
    assert!(page(&mut rx).0.contains("castbuff;1240"), "the list again");

    click(&mut world, "castbuff;1240;Buffs;1;pet");
    let (_, said) = page(&mut rx);
    assert!(said.contains(&"You don't have a pet.".to_string()));
}

/// A scheme: created from the list page, a skill selected on the edit page,
/// then used. Bad and duplicate names are refused.
#[test]
fn a_scheme_is_made_edited_and_used() {
    let (mut world, mut db_rx, mut rx) = world();
    talk(&mut world);
    drain(&mut rx);
    click(&mut world, "support");
    let (list, _) = page(&mut rx);
    assert!(list.contains("You haven't defined any scheme."));

    click(&mut world, "createscheme a/b");
    assert_eq!(
        page(&mut rx).1,
        ["Please use plain alphanumeric characters."]
    );
    click(&mut world, "createscheme My Set");
    let (list, _) = page(&mut rx);
    assert!(list.contains("My Set [0 skill(s)]"));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreBufferScheme { object_id: PLAYER, scheme_name, skills }
            if scheme_name == "My Set" && skills.is_empty()
    )));
    click(&mut world, "createscheme my set");
    assert_eq!(page(&mut rx).1, ["The scheme name already exists."]);

    click(&mut world, "editschemes;Buffs;My Set;1");
    let (edit, _) = page(&mut rx);
    assert!(edit.contains("0 / 24 buffs, 0 / 12 dances/songs"), "{edit}");
    assert!(edit.contains(&format!("npc_{NPC}_skillselect;Buffs;My Set;1240;1")));
    assert!(edit.contains(&format!("npc_{NPC}_editschemes;Dances;My Set;1")));

    click(&mut world, "skillselect;Buffs;My Set;1240;1");
    let (edit, _) = page(&mut rx);
    assert!(edit.contains("1 / 24 buffs"));
    assert!(edit.contains(&format!("npc_{NPC}_skillunselect;Buffs;My Set;1240;1")));
    assert_eq!(scheme_buffer::scheme(&world, PLAYER, "MY SET"), [1240]);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::StoreBufferScheme { skills, .. } if skills == "1240"
    )));

    click(&mut world, "support");
    let (list, _) = page(&mut rx);
    assert!(list.contains("My Set [1 skill(s)]"));
    click(&mut world, "givebuffs;My Set;0");
    assert!(has_buff(&world, PLAYER, 1240));

    click(&mut world, "support");
    drain(&mut rx);
    click(&mut world, "deletescheme;My Set");
    assert!(page(&mut rx).0.contains("You haven't defined any scheme."));
    assert!(world.buffer_schemes.is_empty());
}

/// With `BufferStaticCostPerBuff` set, a scheme costs that per skill, and a
/// player who cannot pay gets nothing.
#[test]
fn a_scheme_costs_per_skill_when_set() {
    let (mut world, _db, mut rx) = world();
    world.cfg.custom_misc.buffer_static_cost_per_buff = 1500;
    scheme_buffer::set_scheme_in_memory(&mut world, PLAYER, "Pay", vec![1240, 1204]);
    talk(&mut world);
    drain(&mut rx);
    click(&mut world, "support");
    let (list, _) = page(&mut rx);
    assert!(list.contains("Pay [2 skill(s)] - cost: 3,000"));
    assert!(list.contains("givebuffs;Pay;3000\">Use on Me"));

    click(&mut world, "givebuffs;Pay;3000");
    assert!(!has_buff(&world, PLAYER, 1240), "no adena, no buffs");

    give_item(&mut world, PLAYER, 0x4A00_0100, 57, 5000);
    click(&mut world, "givebuffs;Pay;3000");
    assert!(has_buff(&world, PLAYER, 1240) && has_buff(&world, PLAYER, 1204));
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&PLAYER)
            .unwrap()
            .count_of(57),
        2000
    );
}

/// Auto Buff casts the fighter group on a fighter.
#[test]
fn auto_buff_casts_the_class_group() {
    let (mut world, _db, mut rx) = world();
    talk(&mut world);
    drain(&mut rx);
    click(&mut world, "autobuff;me");
    let (main, said) = page(&mut rx);
    assert_eq!(said, ["Auto buff applied successfully!"]);
    assert!(main.contains("Macro Support"));
    // Prophecy of Fire (1356), last of the buffs, replaces several of the
    // earlier ones, as it would cast by hand.
    assert!(has_buff(&world, PLAYER, 1356), "Prophecy of Fire");
    // Might is a `P` skill in Essence: applying it leaves no buff.
    assert!(!has_buff(&world, PLAYER, 1068), "Might");
    assert!(has_buff(&world, PLAYER, 51169), "the last dance");
    assert!(
        !has_buff(&world, PLAYER, 1085),
        "Acumen is the mage group's"
    );
}

/// At most `BufferMaxSchemesPerChar` schemes, the same when loading.
#[test]
fn the_scheme_cap_holds_at_load() {
    let (mut world, ..) = world();
    for i in 0..6 {
        scheme_buffer::set_scheme_in_memory(&mut world, PLAYER, &format!("S{i}"), vec![]);
    }
    assert_eq!(
        scheme_buffer::player_schemes(&world, PLAYER).unwrap().len(),
        4
    );
}
