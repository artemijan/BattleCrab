//! Round 16, network batch 10: the skill, shortcut, macro and progression
//! windows — `SkillList`'s toggle order and trailing int, `SkillCoolTime`
//! leaving out toggles, `ExStorageMaxCount`'s config limits, the shortcut
//! panel losing an item that left the bag, a shot shortcut disarming its
//! auto-use, the macro name check, mentees in id order and a Sayune jumper
//! logging out mid-flight.

use super::*;

use crate::data::sayune_data::SayuneData;
use crate::game_loop::client::shortcuts;
use crate::model::components::skills::{
    ClanSkills, OptionSkills, Reuses, SkillBook, SkillEnchants,
};
use crate::model::components::space::SayuneRequest;

const PLAYER: i32 = 3001;
/// Vicious Stance — operate type T.
const TOGGLE: i32 = 312;
/// Power Strike — operate type A1, no shared reuse group.
const ACTIVE: i32 = 3;
/// Soulshot (D-grade), `etcitem_type` SOULSHOT.
const SOULSHOT_D: i32 = 1463;

fn ints(bytes: &[u8]) -> Vec<i32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i32::from_le_bytes(*c))
        .collect()
}

/// `SkillList`: Java sorts the toggles after everything else, and the
/// closing `_lastLearnedSkillId` is 0 unless a learn set it (it was -1).
#[test]
fn skill_list_puts_toggles_last_and_ends_with_zero() {
    let mut data = GameData::for_test();
    data.skill_data = dist::skills_owned();
    let book = SkillBook([(TOGGLE, 1), (ACTIVE, 1)].into_iter().collect());
    let pkt = crate::network::enter_world::skill_list(
        &book,
        &SkillEnchants::default(),
        &ClanSkills::default(),
        &OptionSkills::default(),
        false,
        &data,
    );
    assert_eq!(pkt[0], 0x5F);
    assert_eq!(i32::from_le_bytes([pkt[1], pkt[2], pkt[3], pkt[4]]), 2);
    // Each row: int passive, short level, short sub-level, int id, int group,
    // byte disabled, byte enchantable = 18 bytes.
    let row_id = |row: usize| {
        let at = 5 + row * 18 + 8;
        i32::from_le_bytes([pkt[at], pkt[at + 1], pkt[at + 2], pkt[at + 3]])
    };
    assert_eq!(row_id(0), ACTIVE, "the active skill first");
    assert_eq!(row_id(1), TOGGLE, "the toggle last");
    let tail = &pkt[pkt.len() - 4..];
    assert_eq!(i32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]), 0);
}

/// `SkillCoolTime` skips a timestamp whose skill `isNotBroadcastable()` —
/// a toggle on reuse is not listed, an active skill is.
#[test]
fn skill_cool_time_leaves_out_toggles() {
    let skills = dist::skills_owned();
    assert!(skills.get(TOGGLE, 1).unwrap().not_broadcastable);
    assert!(!skills.get(ACTIVE, 1).unwrap().not_broadcastable);
    let reuse = |level| model::SkillReuse {
        skill_level: level,
        until_tick: 1_000,
        total_ms: 60_000,
    };
    let reuses = Reuses(
        [(TOGGLE, reuse(1)), (ACTIVE, reuse(1))]
            .into_iter()
            .collect(),
    );
    let pkt = server_packets::skill_cool_time(&reuses, 0, &skills);
    let f = ints(&pkt[1..]);
    assert_eq!(f[0], 1, "one entry");
    assert_eq!(f[1], ACTIVE);
}

/// `ExStorageMaxCount`'s freight and clan-warehouse fields are the
/// `ALT_FREIGHT_SLOTS` / `WAREHOUSE_SLOTS_CLAN` config values, and the
/// private warehouse is the race's config base.
#[test]
fn storage_max_count_reads_the_config_limits() {
    let (world, ..) = test_world();
    let mut cfg = world.cfg.character.clone();
    cfg.freight_slots = 77;
    cfg.warehouse_slots_clan = 222;
    cfg.warehouse_slots_no_dwarf = 111;
    let mods = crate::model::components::stats::StatModifiers::default();
    let pkt = crate::network::enter_world::ex_storage_max_count(0, false, &cfg, &mods);
    let f = ints(&pkt[3..]);
    assert_eq!(f.len(), 12);
    assert_eq!(f[1], 111, "warehouse");
    assert_eq!(f[2], 77, "freight");
    assert_eq!(f[3], 222, "clan warehouse");
    assert_eq!(f[9], cfg.inventory_max_quest_items, "quest tab last");
}

fn shortcut_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

/// `PlayerInventory.removeItem` → `removeItemFromShortcut`: an item that
/// leaves the bag whole takes its panel slot with it, and the panel is sent
/// again.
#[test]
fn an_item_leaving_the_bag_leaves_the_panel() {
    let (mut world, mut rx) = shortcut_world();
    give_item(&mut world, PLAYER, 0x4000_0001, SOULSHOT_D, 10);
    shortcuts::handle_request_short_cut_reg(
        &mut world,
        1,
        &shortcut_reg_body(1, 3, 0x4000_0001, 0),
    );
    assert_eq!(player_shortcuts(&world, PLAYER).len(), 1);
    drain(&mut rx);

    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .remove_by_object_id(0x4000_0001, 10);
    crate::game_loop::items::item_lock::drop_requests_of_removed(&mut world, PLAYER);

    assert!(player_shortcuts(&world, PLAYER).is_empty());
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::SHORT_CUT_INIT),
        "the panel is re-sent"
    );
}

/// `Shortcuts.deleteShortcut` on a shot item's slot disarms that shot's
/// auto-use (`ExAutoSoulShot(id, false, 0)`), then relights every shot still
/// armed after the panel.
#[test]
fn deleting_a_shot_shortcut_disarms_its_auto_use() {
    let (mut world, mut rx) = shortcut_world();
    const OTHER_SHOT: i32 = 3947; // Blessed Spiritshot (No Grade)
    give_item(&mut world, PLAYER, 0x4000_0001, SOULSHOT_D, 10);
    shortcuts::handle_request_short_cut_reg(
        &mut world,
        1,
        &shortcut_reg_body(1, 3, 0x4000_0001, 0),
    );
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .auto_shots = vec![SOULSHOT_D, OTHER_SHOT];
    drain(&mut rx);

    shortcuts::handle_request_short_cut_del(&mut world, 1, &3i32.to_le_bytes());

    assert_eq!(
        crate::game_loop::items::auto_shots(&world, PLAYER),
        vec![OTHER_SHOT]
    );
    let pkts = drain(&mut rx);
    assert_eq!(pkts.len(), 3, "disarm, panel, relight");
    assert_eq!(
        pkts[0],
        server_packets::ex_auto_soul_shot(SOULSHOT_D, false, 0)
    );
    assert_eq!(pkts[1][0], server_packets::opcodes::SHORT_CUT_INIT);
    assert_eq!(
        pkts[2],
        server_packets::ex_auto_soul_shot(OTHER_SHOT, true, 0)
    );
}

/// `RequestMakeMacro`: a name another macro already has (case aside) is
/// refused with the enter-the-name message; editing a macro under its own
/// name is not.
#[test]
fn a_macro_name_in_use_is_refused() {
    let (mut world, mut rx) = shortcut_world();
    shortcuts::handle_request_make_macro(
        &mut world,
        1,
        &make_macro_body(0, "Buffs", "d", &[(1, 1177, 1, "")]),
    );
    drain(&mut rx);

    shortcuts::handle_request_make_macro(
        &mut world,
        1,
        &make_macro_body(0, "BUFFS", "d", &[(1, 1177, 1, "")]),
    );
    assert_eq!(
        sm_id(&rx.try_recv().unwrap()),
        server_packets::sm_ids::ENTER_THE_NAME_OF_THE_MACRO
    );
    let count = |world: &World| {
        world
            .objects
            .get_component::<Macros>(&PLAYER)
            .unwrap()
            .entries
            .len()
    };
    assert_eq!(count(&world), 1);

    shortcuts::handle_request_make_macro(
        &mut world,
        1,
        &make_macro_body(1000, "buffs", "d2", &[(1, 1177, 1, "")]),
    );
    let pkt = rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::MACRO_LIST);
    assert_eq!(pkt[1], 2, "MODIFY");
    assert_eq!(count(&world), 1);
}

/// Java checks the name before the command length.
#[test]
fn an_empty_macro_name_is_reported_before_the_command_length() {
    let (mut world, mut rx) = shortcut_world();
    let long = "x".repeat(256);
    shortcuts::handle_request_make_macro(
        &mut world,
        1,
        &make_macro_body(0, "", "d", &[(3, 0, 0, long.as_str())]),
    );
    assert_eq!(
        sm_id(&rx.try_recv().unwrap()),
        server_packets::sm_ids::ENTER_THE_NAME_OF_THE_MACRO
    );
}

/// `MentorManager` keeps a mentor's mentees in a map keyed by id, so
/// `ExMentorList` lists them by id, whatever order the bonds were made in.
#[test]
fn mentees_are_listed_by_id() {
    let mut m = crate::model::mentoring::Mentoring::default();
    m.add(1, 30);
    m.add(1, 10);
    m.add(1, 20);
    assert_eq!(m.mentees_of(1), &[10, 20, 30]);
}

fn sayune_jumper(map_id: i32) -> World {
    let (mut world, ..) = test_world();
    world.data.sayune = SayuneData::load_from(crate::data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let map = world.data.sayune.map(map_id).unwrap().clone();
    world.objects.add_components(
        &PLAYER,
        SayuneRequest {
            map_id,
            selecting: false,
            possible: map.inner.iter().cloned().collect(),
        },
    );
    world
}

fn pos(world: &World) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y, p.z)
}

/// `SayuneRequest.onLogout` (J, fixed — Java never reached it): mid-way on
/// a straight path the jumper is put down at the path's last point.
#[test]
fn logging_out_on_a_straight_path_lands_at_its_end() {
    let mut world = sayune_jumper(12);
    let last = world
        .data
        .sayune
        .map(12)
        .unwrap()
        .inner
        .last()
        .unwrap()
        .xyz();
    crate::game_loop::space::sayune::on_logout(&mut world, PLAYER);
    assert_eq!(pos(&world), last);
    assert!(!world.objects.has_component::<SayuneRequest>(&PLAYER));
}

/// At (or just before) a junction the jumper goes back to the map's start.
#[test]
fn logging_out_before_a_junction_goes_back_to_the_start() {
    let mut world = sayune_jumper(14);
    let start = world.data.sayune.map(14).unwrap().xyz();
    crate::game_loop::space::sayune::on_logout(&mut world, PLAYER);
    assert_eq!(pos(&world), start);
}
