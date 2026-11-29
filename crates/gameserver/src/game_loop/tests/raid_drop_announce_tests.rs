//! `RaidDropAnnounceData` on a raid kill, and the reward rates
//! (`DynamicExpRateData`, an instance's `<rates>`).

use super::*;
use crate::data::instance_data::InstanceRates;
use crate::game_loop::combat::death::rewards::reward_rates;

const CID: u32 = 1;
const OID: i32 = 8301;
const BOSS: i32 = 0x4900_0001;
const BOSS_ID: i32 = 25001;
/// Blue Wolf Breastplate: any tradable item will do.
const ITEM: i32 = 358;

fn raid_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = dist::items_owned();
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    let mut t = crate::data::npc_data::default_template(BOSS_ID);
    t.type_name = "RaidBoss".into();
    t.name = "Test Boss".into();
    t.level = 1;
    t.base_hp_max = 100.0;
    t.drop_list_death = vec![crate::data::npc_data::DropHolder {
        item_id: ITEM,
        min: 1,
        max: 1,
        chance: 100.0,
    }];
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, BOSS, BOSS_ID, "RaidBoss", 1, 0, 0, 0);
    add_hate(&mut world, BOSS, OID, 100.0, 100.0);
    drain(&mut out);
    (world, out)
}

fn kill(world: &mut World) {
    world
        .objects
        .get_component_mut::<Vitals>(&BOSS)
        .unwrap()
        .cur_hp = 1.0;
    crate::game_loop::npc::npc_do_die(world, BOSS, OID);
}

/// Each raid drop is told around the boss (1208); an announced item also
/// goes to every player in `ExRaidDropItemAnnounce`.
#[test]
fn a_raid_drop_is_announced() {
    let (mut world, mut out) = raid_world();
    world.data.raid_drop_announce.insert_for_test(ITEM);
    kill(&mut world);
    let pkts = drain(&mut out);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::C1_DIED_AND_DROPPED_S2_X_S3
    ));
    let ann = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_RAID_DROP_ITEM_ANNOUNCE))
        .expect("the announce");
    let player_name = world
        .objects
        .get_component::<Player>(&OID)
        .unwrap()
        .name
        .clone();
    let mut w = commons::network::PacketWriter::new();
    w.write_sized_string(&player_name);
    let name = w.into_bytes();
    let rest = &ann[3 + name.len()..];
    assert_eq!(&ann[3..3 + name.len()], &name[..]);
    let int = |i: usize| i32::from_le_bytes(rest[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!((int(0), int(1), int(2)), (BOSS_ID + 1_000_000, 1, ITEM));
}

/// An item off the list is still told around the boss, but not announced.
#[test]
fn an_unlisted_drop_is_only_told_around() {
    let (mut world, mut out) = raid_world();
    kill(&mut world);
    let pkts = drain(&mut out);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::C1_DIED_AND_DROPPED_S2_X_S3
    ));
    assert!(
        !pkts
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_RAID_DROP_ITEM_ANNOUNCE))
    );
}

/// `getExpReward`: the dynamic table wins, then the instance's rates (the
/// template's own, else `RateInstance*`), then `RateXp` / `RateSp`.
#[test]
fn the_reward_rates() {
    let (mut world, ..) = test_world();
    world.cfg.rates.rate_xp = 2.0;
    world.cfg.rates.rate_sp = 3.0;
    world.cfg.rates.rate_instance_xp = 4.0;
    world.cfg.rates.rate_instance_sp = 5.0;
    assert_eq!(reward_rates(&world, None, 40), (2.0, 3.0));
    assert_eq!(
        reward_rates(&world, Some(InstanceRates::default()), 40),
        (4.0, 5.0)
    );
    let own = InstanceRates {
        exp: Some(7.0),
        ..Default::default()
    };
    assert_eq!(reward_rates(&world, Some(own), 40), (7.0, 5.0));

    world.data.dynamic_exp_rates.insert_for_test(40, 1.5, 0.5);
    assert_eq!(reward_rates(&world, Some(own), 40), (1.5, 0.5));
    // A level without a row is 1 once the table is on.
    assert_eq!(reward_rates(&world, None, 41), (1.0, 1.0));
}
