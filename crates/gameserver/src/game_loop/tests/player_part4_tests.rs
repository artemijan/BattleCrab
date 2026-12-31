use super::*;
use commons::number::ToNumber;
use data::model::components::commerce::PrivateStore;
use data::model::components::skills::{SkillBook, TransformGrantedSkills};
use network::server_packets::opcodes;

const PLAYER: i32 = 3201;
const OTHER: i32 = 3202;
const SECOND_GM: i32 = 3203;

fn listed_ids(packet: &[u8]) -> Vec<i32> {
    // passive i32, level i16, sub-level i16, id i32, reuse group i32, two
    // bytes.
    const ENTRY: usize = 4 + 2 + 2 + 4 + 4 + 1 + 1;

    assert_eq!(packet[0], 0x5F);
    let count = i32::from_le_bytes(packet[1..5].try_into().unwrap()).to_usize();
    (0..count)
        .map(|i| {
            let at = 5 + i * ENTRY + 8;
            i32::from_le_bytes(packet[at..at + 4].try_into().unwrap())
        })
        .collect()
}

fn dist_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    dist_player(PLAYER, (0, 0, 0))
}

fn learn(world: &mut World, skills: &[(i32, i32)]) {
    world
        .comp_mut::<SkillBook>(PLAYER)
        .0
        .extend(skills.iter().copied());
}

#[test]
fn alchemy_skills_stay_off_the_skill_list() {
    let (mut world, _rx) = dist_world();
    learn(&mut world, &[(17920, 2), (1177, 1)]);
    let ids = listed_ids(&crate::game_loop::helpers::skill_list_packet(&world, PLAYER).unwrap());
    assert!(!ids.contains(&17920), "the alchemy recipe is not listed");
    assert!(ids.contains(&1177), "an ordinary skill is");
}

#[test]
fn a_transformed_player_lists_passives_and_the_forms_skills() {
    let (mut world, _rx) = dist_world();
    learn(&mut world, &[(1177, 1), (239, 1)]);
    let before = listed_ids(&crate::game_loop::helpers::skill_list_packet(&world, PLAYER).unwrap());
    assert!(before.contains(&1177) && before.contains(&239));

    world.player_mut(PLAYER).transform_id = 1;
    let mut book = world.comp::<SkillBook>(PLAYER).clone();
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

#[test]
fn logging_out_ends_both_sides_of_a_snoop() {
    let (mut world, ..) = combat_test_world();
    let _gm = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let _target = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    let link = |world: &mut World, gm: i32| {
        world.player_mut(OTHER).snoop_listeners = vec![gm];
        world.player_mut(gm).snooped = vec![OTHER];
    };

    link(&mut world, PLAYER);
    crate::game_loop::net::store_and_remove_player(&mut world, PLAYER);
    commons::assert_empty!(world.player(OTHER).snoop_listeners);

    let _gm = ingame_player(&mut world, 3, SECOND_GM, 0, 0, 0);
    link(&mut world, SECOND_GM);
    crate::game_loop::net::store_and_remove_player(&mut world, OTHER);
    commons::assert_empty!(world.player(SECOND_GM).snooped);
}

#[test]
fn a_newcomer_reads_an_open_stores_title() {
    let (mut world, ..) = combat_test_world();
    let _owner = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.player_mut(PLAYER).store_type = 1;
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
