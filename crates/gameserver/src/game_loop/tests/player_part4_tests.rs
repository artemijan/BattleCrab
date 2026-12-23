//! Parity round 11, `Player` lines 12000-end: what `getSkillList` leaves
//! off the skill window, `deleteMe`'s snoop unlinking, and `sendInfo`'s store
//! title for a player who comes into view.

use super::*;
use crate::model::components::commerce::PrivateStore;
use crate::model::components::skills::{SkillBook, TransformGrantedSkills};
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 3201;
const OTHER: i32 = 3202;
const SECOND_GM: i32 = 3203;

/// The skill ids a `SkillList` packet carries.
fn listed_ids(packet: &[u8]) -> Vec<i32> {
    assert_eq!(packet[0], 0x5F);
    let count = i32::from_le_bytes(packet[1..5].try_into().unwrap()) as usize;
    // passive i32, level i16, sub-level i16, id i32, reuse group i32, two bytes.
    const ENTRY: usize = 4 + 2 + 2 + 4 + 4 + 1 + 1;
    (0..count)
        .map(|i| {
            let at = 5 + i * ENTRY + 8;
            i32::from_le_bytes(packet[at..at + 4].try_into().unwrap())
        })
        .collect()
}

fn dist_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

fn learn(world: &mut World, skills: &[(i32, i32)]) {
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .extend(skills.iter().copied());
}

/// `getSkillList` skips `SkillTreeData.isAlchemySkill(id, level)`: the
/// alchemy recipes live in `ExAlchemySkillList`, not on Alt+K.
#[test]
fn alchemy_skills_stay_off_the_skill_list() {
    let (mut world, _rx) = dist_world();
    // Windy Healing Potion 2 (alchemy tree) and Wind Strike.
    learn(&mut world, &[(17920, 2), (1177, 1)]);
    let ids = listed_ids(&crate::game_loop::helpers::skill_list_packet(&world, PLAYER).unwrap());
    assert!(!ids.contains(&17920), "the alchemy recipe is not listed");
    assert!(ids.contains(&1177), "an ordinary skill is");
}

/// Transformed with transform skills, `getSkillList` keeps only what
/// `allowOnTransform` (the passives) and adds the form's own skills.
#[test]
fn a_transformed_player_lists_passives_and_the_forms_skills() {
    let (mut world, _rx) = dist_world();
    // Wind Strike (active), Expertise (passive), Dismount (the form's).
    learn(&mut world, &[(1177, 1), (239, 1)]);
    let before = listed_ids(&crate::game_loop::helpers::skill_list_packet(&world, PLAYER).unwrap());
    assert!(before.contains(&1177) && before.contains(&239));

    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .transform_id = 1;
    let mut book = world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .clone();
    let mut granted = TransformGrantedSkills::default();
    granted.grant(&mut book, 839, 1);
    world.objects.add_components(&PLAYER, (book, granted));

    let ids = listed_ids(&crate::game_loop::helpers::skill_list_packet(&world, PLAYER).unwrap());
    assert!(
        !ids.contains(&1177),
        "an active skill of the player is hidden"
    );
    assert!(ids.contains(&239), "a passive stays");
    assert!(ids.contains(&839), "the form's skill shows");
}

/// `deleteMe`: `player.removeSnooper(this)` for everyone this GM snoops and
/// `player.removeSnooped(this)` for every GM snooping this player. The port
/// left the GM registered, so after a relog under the same id it heard the
/// target again without asking.
#[test]
fn logging_out_ends_both_sides_of_a_snoop() {
    let (mut world, ..) = combat_test_world();
    let _gm = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let _target = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    let link = |world: &mut World, gm: i32| {
        world
            .objects
            .get_component_mut::<Player>(&OTHER)
            .unwrap()
            .snoop_listeners = vec![gm];
        world
            .objects
            .get_component_mut::<Player>(&gm)
            .unwrap()
            .snooped = vec![OTHER];
    };

    // The GM leaves: the target keeps no listener.
    link(&mut world, PLAYER);
    crate::game_loop::net::store_and_remove_player(&mut world, PLAYER);
    assert!(
        world
            .objects
            .get_component::<Player>(&OTHER)
            .unwrap()
            .snoop_listeners
            .is_empty()
    );

    // The target leaves: the GM snoops nobody.
    let _gm = ingame_player(&mut world, 3, SECOND_GM, 0, 0, 0);
    link(&mut world, SECOND_GM);
    crate::game_loop::net::store_and_remove_player(&mut world, OTHER);
    assert!(
        world
            .objects
            .get_component::<Player>(&SECOND_GM)
            .unwrap()
            .snooped
            .is_empty()
    );
}

/// `sendInfo` follows the `CharInfo` with the open store's title
/// (`PrivateStoreMsgSell` here). The port sent it only to those in view when
/// the store opened, so anyone arriving later saw a store with no sign.
#[test]
fn a_newcomer_reads_an_open_stores_title() {
    let (mut world, ..) = combat_test_world();
    let _owner = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .store_type = 1;
    world.objects.add_components(
        &PLAYER,
        PrivateStore {
            title: "Cheap".into(),
            ..Default::default()
        },
    );
    let mut viewer = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    drain(&mut viewer);

    crate::game_loop::space::visibility::on_enter_world(&world, 2, OTHER);
    let out = drain(&mut viewer);
    let msg = out
        .iter()
        .find(|p| p[0] == opcodes::PRIVATE_STORE_MSG)
        .expect("the store title");
    let mut r = commons::network::PacketReader::new(&msg[1..]);
    assert_eq!(r.read_i32(), Some(PLAYER));
    assert_eq!(r.read_string().as_deref(), Some("Cheap"));
}
