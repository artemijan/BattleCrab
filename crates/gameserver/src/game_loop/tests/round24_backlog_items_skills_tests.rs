//! Round 24 backlog: items, skills and data.

use super::*;

use crate::game_loop::space::position;
use data::model::inventory::{ItemAppearance, PaperdollSlot};
use data::model::skill::active_buff::ActiveBuff;
use network::server_packets::sm_ids;

const PLAYER: i32 = 9240;

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .map_or(0, |i| i.count_of(item_id))
}

/// J, fixed: `ItemSkills` items with no `default_action` whose skill consumes
/// the item itself get `SKILL_REDUCE` (escape scrolls, elixirs, buff items),
/// so a cast no longer takes a second one as a reagent; and a scroll with no
/// handler either gets both when its skill teleports. Nothing else is touched.
#[test]
fn self_consuming_item_skills_get_skill_reduce() {
    use data::item_data::kinds::{ActionType as A, ItemHandler as H, ItemKind};
    use data::item_data::template::ItemTemplate;
    use data::model::skill::effects::SkillEffect;
    const REAGENT: i32 = 9_299;
    let teleport = || vec![SkillEffect::Teleport { x: 1, y: 2, z: 3 }];
    // Each item's one skill has the item's id: what it consumes, its effects.
    let rows = [
        (
            "its skill consumes it",
            (ItemKind::Etc, H::ItemSkills, A::None),
            (9_201, vec![]),
            (H::ItemSkills, A::SkillReduce),
        ),
        (
            "its skill consumes another item",
            (ItemKind::Etc, H::ItemSkills, A::None),
            (REAGENT, teleport()),
            (H::ItemSkills, A::None),
        ),
        (
            "no handler, and its skill teleports",
            (ItemKind::Etc, H::None, A::None),
            (0, teleport()),
            (H::ItemSkills, A::SkillReduce),
        ),
        (
            "no handler, and an inert skill",
            (ItemKind::Etc, H::None, A::None),
            (9_204, vec![]),
            (H::None, A::None),
        ),
        (
            "an action of its own",
            (ItemKind::Etc, H::ItemSkills, A::Other),
            (9_205, vec![]),
            (H::ItemSkills, A::Other),
        ),
        (
            "not an EtcItem",
            (ItemKind::Weapon, H::ItemSkills, A::None),
            (9_206, vec![]),
            (H::ItemSkills, A::None),
        ),
    ];
    let mut items = data::ItemData::empty();
    let mut skills = data::SkillData::empty();
    let mut expected = Vec::new();
    for (item_id, row) in (9_201..).zip(rows) {
        let (name, (kind, handler, default_action), (item_consume_id, effects), after) = row;
        items.insert_for_test(ItemTemplate {
            item_id,
            kind,
            handler,
            default_action,
            item_skills: vec![(item_id, 1)],
            ..ItemTemplate::for_test()
        });
        skills.insert_for_test(Skill {
            id: item_id,
            level: 1,
            item_consume_id,
            item_consume_count: 1,
            effects,
            ..Default::default()
        });
        expected.push((item_id, name, after));
    }

    items.fix_item_skill_actions(&skills);

    for (item_id, name, after) in expected {
        let t = items.get(item_id).unwrap();
        assert_eq!((t.handler, t.default_action), after, "{name}");
    }
}

/// Scroll of Escape: Alligator Island (37025 → skill 9967) spends one scroll
/// per use, where Java spent two.
#[test]
fn an_escape_scroll_spends_one_per_use() {
    const SCROLL: i32 = 37025;
    const SCROLL_OID: i32 = 990_401;
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    world.cfg.character.offset_on_teleport_enabled = false;
    let mut rx = ingame_player(&mut world, 1, PLAYER, 147491, -56633, -2776);
    give_item(&mut world, PLAYER, SCROLL_OID, SCROLL, 2);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(SCROLL_OID));
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::Casting>(&PLAYER),
        "the scroll casts its skill"
    );
    assert_eq!(count(&world, SCROLL), 1, "one scroll spent");
    advance_ticks(&mut world, 40);
    let (x, _, _) = position::pos_of(&world, PLAYER).unwrap();
    assert_ne!(x, 147491, "teleported");
    assert_eq!(count(&world, SCROLL), 1, "and no second one");
}

/// `onVisualLifeTimeEnd` → `broadcastUserInfo(APPAREANCE)`: the self
/// `UserInfo` carries the header and the appearance block alone.
#[test]
fn an_expired_look_sends_the_appearance_user_info() {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    give_item(&mut world, PLAYER, 0x3100_0001, 80, 1);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_item_appearance(
            0x3100_0001,
            ItemAppearance {
                visual_id: 2500,
                stone_id: 0,
                life_time: commons::util::now_millis() - 1,
            },
        );
    drain(&mut rx);
    crate::game_loop::items::appearance::sweep(&mut world);
    let out = drain(&mut rx);
    let ui = out
        .iter()
        .find(|p| p[0] == network::user_info::OPCODE_USER_INFO)
        .expect("a UserInfo");
    let block = data::enums::UserInfoType::Appearance.block_length();
    let init_size = i32::from_le_bytes([ui[5], ui[6], ui[7], ui[8]]);
    assert_eq!(init_size, 5 + block);
    // opcode, object id, size, mask-bit count, three mask bytes, the block.
    assert_eq!(ui.len(), 1 + 4 + 4 + 2 + 3 + block as usize);
    assert!(has_sm(
        &out,
        sm_ids::S1_HAS_BEEN_RESTORED_TO_ITS_PREVIOUS_APPEARANCE_AS_ITS_TEMPORARY_MODIFICATION_HAS_EXPIRED
    ));
}

fn items_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4100_0000..0x4100_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

fn lhand(world: &World) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .unwrap()
        .paperdoll_object_id(PaperdollSlot::LHand)
}

/// `BowCrossRodListener` under `reloadEquippedItems`: a bow comes back with
/// its arrows loaded.
#[test]
fn a_reload_keeps_the_bow_loaded() {
    let (mut world, _rx) = items_world();
    let arrows = inventory::add_inventory_item(&mut world, PLAYER, 17, 100).unwrap()[0];
    grant_and_equip(&mut world, PLAYER, 1, 14);
    assert_eq!(lhand(&world), arrows, "the bow loads its arrows");
    items::reload_equipped_items(&mut world, 1, PLAYER);
    assert_eq!(lhand(&world), arrows, "still loaded after the reload");
}

/// J, fixed: Java's rod listener empties the left hand and puts nothing back;
/// the reload keeps the lure.
#[test]
fn a_reload_keeps_the_rod_s_lure() {
    let (mut world, _rx) = items_world();
    let lure = inventory::add_inventory_item(&mut world, PLAYER, 6519, 10).unwrap()[0];
    grant_and_equip(&mut world, PLAYER, 1, 6529);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .equip_ammunition(lure);
    items::reload_equipped_items(&mut world, 1, PLAYER);
    assert_eq!(lhand(&world), lure);
}

/// A freight send to an offline recipient that beats their freight preview
/// waits for it: nothing moves until the rows are read, then the capacity
/// check runs up front.
#[test]
fn a_freight_send_waits_for_the_preview() {
    use data::model::components::player::LastFolkNpc;
    use network::client_packets::opcodes as cop;

    let (mut world, mut db, _link) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4200_0000..0x4200_0200;
    world.cfg.character.freight_slots = 2;
    let chr = dummy_char(9241, "Sender");
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(9241, "Sender"), dummy_char(9242, "Alt")],
        bundle,
    );
    add_test_npc(&mut world, 990_500, 30001, "Warehouse", 70, 0, 0, 0);
    world.objects.add_components(&9241, LastFolkNpc(990_500));
    inventory::add_inventory_item(&mut world, 9241, 10649, 10).unwrap();
    inventory::add_inventory_item(&mut world, 9241, 57, 5_000).unwrap();
    let feather = world
        .objects
        .get_component::<Inventory>(&9241)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == 10649)
        .unwrap()
        .object_id;
    drain(&mut rx);
    drain_db(&mut db);

    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(9242);
    w.write_i32(1);
    w.write_i32(feather);
    w.write_i64(4);
    on_packet(&mut world, 1, w.into_bytes());
    let held = |w: &World, id| {
        w.objects
            .get_component::<Inventory>(&9241)
            .unwrap()
            .count_of(id)
    };
    assert_eq!(held(&world, 10649), 10, "nothing moved yet");
    assert_eq!(held(&world, 57), 5_000, "no fee yet");
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadFreightPreview { char_id: 9242, .. })),
        "the recipient's freight is read"
    );

    // Their freight is full: the send is refused before anything moves.
    crate::game_loop::commerce::warehouse::on_freight_preview(&mut world, 1, 9242, vec![1, 2]);
    assert_eq!(held(&world, 10649), 10);
    assert_eq!(held(&world, 57), 5_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED
    ));
    assert!(
        !drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::AddFreightItems { .. }))
    );
}

/// `BuffInfo.setInUse(true)`: a buff coming back into use is felt again, but
/// one restored at login (`hideStartMessage`) says nothing.
#[test]
fn a_restored_buff_coming_back_into_use_is_not_felt() {
    for restored in [false, true] {
        let (mut world, ..) = test_world();
        let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
        world.data.skill_data.insert_for_test(Skill {
            id: 9_241,
            name: "Restored".into(),
            ..Default::default()
        });
        let mut buff = ActiveBuff::passive_pump(9_241, 1, Vec::new());
        buff.passive = false;
        buff.hide_start_message = restored;
        world
            .objects
            .get_component_mut::<data::model::components::skills::Buffs>(&PLAYER)
            .unwrap()
            .0
            .push(buff);
        drain(&mut rx);
        // Hidden before, in use now: `setInUse(true)`.
        crate::game_loop::skills::effects::notify_buff_list_change(
            &world,
            PLAYER,
            &[(9_241, 1, false, true, 0, 0)],
            None,
        );
        assert_eq!(
            has_sm(&drain(&mut rx), sm_ids::S1_S_EFFECT_CAN_BE_FELT),
            !restored,
            "restored at login: {restored}"
        );
    }
}

/// `NpcData.parse`: a `<skillList>` row whose skill SkillData lacks is skipped
/// (`skill not found`), so a repeated id keeps the level that exists. Without
/// the skills to check against, the last row wins and the unknown one stays.
#[test]
fn an_npc_skill_row_without_its_skill_is_skipped() {
    use data::npc_data::{NPCS_DIR, NpcData};
    const NPC: i32 = 41_240;
    let mut skills = data::skill_data::SkillData::empty();
    skills.insert_for_test(Skill {
        id: 9_242,
        level: 2,
        ..Default::default()
    });
    let xml = format!(
        r#"<list><npc id="{NPC}" level="1" type="Monster" name="Caster"><skillList>
            <skill id="9242" level="2" />
            <skill id="9242" level="1" />
            <skill id="9243" level="1" />
        </skillList></npc></list>"#
    );
    let (checked, unchecked) =
        super::effect_scope_tests::with_datapack_file("npc_skill_rows", NPCS_DIR, &xml, |root| {
            (
                NpcData::load_with_skills(root, false, &skills, false),
                NpcData::load_from_with(root, false),
            )
        });
    assert_eq!(checked.get(NPC).unwrap().skill_list, [(9_242, 2)]);
    assert_eq!(
        unchecked.get(NPC).unwrap().skill_list,
        [(9_242, 1), (9_243, 1)]
    );
}
