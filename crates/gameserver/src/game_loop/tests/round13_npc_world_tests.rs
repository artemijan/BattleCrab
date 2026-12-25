//! Round 13 parity: the NPC world (`Guard`, `Monster`, `MinionList`,
//! `RaidBoss`, `Chest`, `MpRewardTask`).

use super::*;

use crate::game_loop::npc::minions::{self, MinionOf};
use data::model::components::stats::Vitals;
use data::model::npc::{AggroInfo, AggroList, Npc, NpcAi, NpcIntention};
use data::npc_data::MinionHolder;

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const GUARD_ID: i32 = 43000;
const LEADER_ID: i32 = 43001;
pub(super) const RAID_LEADER_ID: i32 = 43002;
const MINION_ID: i32 = 43003;
const CHEST_ID: i32 = 43004;
pub(super) const LEADER_OID: i32 = NPC_OID;

fn template(id: i32, type_name: &str) -> data::npc_data::NpcTemplate {
    let mut t = data::npc_data::default_template(id);
    t.type_name = type_name.into();
    t.name = format!("Npc {id}");
    t.level = 20;
    t.base_hp_max = 1000.0;
    t.collision_radius = 15.0;
    t
}

/// A world with a plain leader and a raid leader, each with an escort, and
/// the runtime allocator set past the hand-placed leader.
pub(super) fn npc_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world
        .data
        .npc_data
        .insert_for_test(template(MINION_ID, "Monster"));
    for (id, kind) in [(LEADER_ID, "Monster"), (RAID_LEADER_ID, "RaidBoss")] {
        let mut t = template(id, kind);
        t.minions = vec![MinionHolder {
            npc_id: MINION_ID,
            count: 2,
            group: "Privates".into(),
        }];
        world.data.npc_data.insert_for_test(t);
    }
    world.id_pool = 0x2300_0000..0x2300_1000;
    world.next_npc_object_id = LEADER_OID + 1;
    (world, db, l)
}

pub(super) fn place_leader(world: &mut World, npc_id: i32) {
    add_test_npc(world, LEADER_OID, npc_id, "Monster", 20, 0, 0, 0);
    minions::spawn_minions(world, LEADER_OID);
}

pub(super) fn minions_of(world: &mut World, master: i32) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&Npc, &MinionOf, &Vitals)>(|(n, m, v)| {
            if m.0 == master && !v.dead {
                out.push(n.object_id);
            }
        });
    out
}

/// `Guard.addDamage`: the struck guard and every other guard within 500 take
/// 10 hate on the attacker; one further out is left alone.
#[test]
fn a_struck_guard_brings_the_guards_around_it() {
    let (mut world, _db, _l) = combat_test_world();
    world
        .data
        .npc_data
        .insert_for_test(template(GUARD_ID, "Guard"));
    let _out = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, GUARD_ID, "Guard", 20, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, GUARD_ID, "Guard", 20, 400, 0, 0);
    add_test_npc(&mut world, NPC_OID + 2, GUARD_ID, "Guard", 20, 900, 0, 0);

    combat::npc_receive_damage(&mut world, NPC_OID, PLAYER, 1.0, combat::DamageHit::SKILL);

    assert!(
        hate_on(&world, NPC_OID, PLAYER) >= 10.0,
        "the struck guard adds 10 on top of the blow's hate"
    );
    assert_eq!(
        hate_on(&world, NPC_OID + 1, PLAYER),
        10.0,
        "a guard 300 away joins with 10"
    );
    assert_eq!(
        hate_on(&world, NPC_OID + 2, PLAYER),
        0.0,
        "a guard 800 away is out of the 500 call"
    );
}

/// `Monster.doCast`: the AI's own cast of a buff at a player is refused; a
/// debuff with a positive effect point still goes off (J, fixed), and a
/// script's deliberate cast (`start_cast` straight, as `npc_do_cast` does) is
/// not stopped (J, fixed: the Maguen's plasma).
#[test]
fn a_monster_aimed_at_a_player_casts_no_buff() {
    use crate::game_loop::npc::cast::monster_buff_on_player;
    use data::model::components::combat::Casting;
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 40001, "Monster", 5, 50, 0, 0);
    let buff = crate::game_loop::skills::skill_by_id(&world, 91, 1).expect("registered");

    assert!(monster_buff_on_player(&world, NPC_OID, PLAYER, &buff));
    assert!(!monster_buff_on_player(&world, NPC_OID, NPC_OID, &buff));
    let mut debuff = buff.clone();
    debuff.is_debuff = true;
    debuff.effect_point = 100;
    assert!(!monster_buff_on_player(&world, NPC_OID, PLAYER, &debuff));

    crate::game_loop::npc::cast::start_cast(&mut world, NPC_OID, PLAYER, &buff);
    assert!(
        world.objects.has_component::<Casting>(&NPC_OID),
        "a script's cast goes off"
    );
}

/// `Monster.deleteMe` → `onMasterDie(true)`: a deleted leader takes its
/// escort along even when it is no raid; a decaying corpse does not.
#[test]
fn a_deleted_leader_takes_its_escort_but_a_corpse_does_not() {
    let (mut world, _db, _l) = npc_world();
    place_leader(&mut world, LEADER_ID);
    let escort = minions_of(&mut world, LEADER_OID);
    assert_eq!(escort.len(), 2);

    crate::game_loop::npc::death::delete_me(&mut world, LEADER_OID);

    for m in escort {
        assert!(
            !world.objects.has_component::<Npc>(&m),
            "minion {m} goes with its deleted leader"
        );
    }

    // The same leader again, this time left as a corpse that decays.
    let (mut world, _db, _l) = npc_world();
    place_leader(&mut world, LEADER_ID);
    let escort = minions_of(&mut world, LEADER_OID);
    crate::game_loop::npc::death::on_decay(&mut world, LEADER_OID);
    for m in escort {
        assert!(
            world.objects.has_component::<Npc>(&m),
            "an ordinary leader's escort outlives its body"
        );
    }
}

/// `MinionRespawnTask`: a minion coming back to a leader in a fight takes the
/// leader's aggro list and attacks.
#[test]
fn a_respawned_minion_takes_up_its_leaders_fight() {
    let (mut world, _db, _l) = npc_world();
    let _out = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    place_leader(&mut world, RAID_LEADER_ID);
    let escort = minions_of(&mut world, LEADER_OID);
    let gone = escort[0];
    {
        let v = world.objects.get_component_mut::<Vitals>(&gone).unwrap();
        v.cur_hp = 0.0;
        v.dead = true;
    }
    minions::on_minion_die(&mut world, gone);
    crate::game_loop::npc::death::on_decay(&mut world, gone);
    world
        .objects
        .get_component_mut::<AggroList>(&LEADER_OID)
        .unwrap()
        .0
        .insert(
            PLAYER,
            AggroInfo {
                hate: 50.0,
                damage: 0.0,
            },
        );

    minions::handle_minion_respawn(&mut world, LEADER_OID, gone);

    // `MinionRespawnTask` revives the very minion that died.
    let back: Vec<i32> = minions_of(&mut world, LEADER_OID)
        .into_iter()
        .filter(|&m| m == gone)
        .collect();
    assert_eq!(back.len(), 1, "the same minion returns");
    assert_eq!(
        hate_on(&world, back[0], PLAYER),
        50.0,
        "with the leader's hate"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&back[0])
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "and goes after it"
    );
    assert_eq!(
        hate_on(&world, escort[1], PLAYER),
        0.0,
        "the minion that never left is not touched"
    );
}

/// `Chest.isMovementDisabled()` is always true.
#[test]
fn a_chest_never_moves() {
    let (mut world, _db, _l) = npc_world();
    world
        .data
        .npc_data
        .insert_for_test(template(CHEST_ID, "Chest"));
    let oid = crate::game_loop::npc::spawn::spawn_npc_at(&mut world, CHEST_ID, 0, 0, 0, 0).unwrap();
    assert!(crate::game_loop::skills::abnormal::is_movement_disabled(
        &world, oid
    ));
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn heard(packets: &[Vec<u8>], track: &str) -> bool {
    let needle = utf16(track);
    packets.iter().any(|p| {
        p.first() == Some(&server_packets::opcodes::PLAY_SOUND)
            && p.windows(needle.len()).any(|w| w == needle.as_slice())
    })
}

/// `RaidBoss.onSpawn`: the players around hear its `RaidSpawnMusic`
/// (`Rm01_A` by default); an ordinary monster plays nothing.
#[test]
fn a_raid_boss_spawns_to_its_music() {
    let (mut world, _db, _l) = npc_world();
    let mut out = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let mut t = template(RAID_LEADER_ID, "RaidBoss");
    t.ai_params.insert("RaidSpawnMusic".into(), "Rm02_A".into());
    world.data.npc_data.insert_for_test(t);
    drain(&mut out);

    crate::game_loop::npc::spawn::spawn_npc_at(&mut world, MINION_ID, 100, 0, 0, 0).unwrap();
    assert!(
        !drain(&mut out)
            .iter()
            .any(|p| p.first() == Some(&server_packets::opcodes::PLAY_SOUND)),
        "a monster spawns silently"
    );

    crate::game_loop::npc::spawn::spawn_npc_at(&mut world, RAID_LEADER_ID, 100, 0, 0, 0).unwrap();
    assert!(heard(&drain(&mut out), "Rm02_A"), "the raid's own track");

    world
        .data
        .npc_data
        .insert_for_test(template(RAID_LEADER_ID + 10, "RaidBoss"));
    crate::game_loop::npc::spawn::spawn_npc_at(&mut world, RAID_LEADER_ID + 10, 100, 0, 0, 0)
        .unwrap();
    assert!(heard(&drain(&mut out), "Rm01_A"), "the default track");
}

/// `MpRewardTask`: a `DIFF` reward's tick is Java's `int / int` — 53 over 10
/// ticks pays 5 a tick.
#[test]
fn a_diff_mp_reward_pays_whole_points_a_tick() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut t = world.data.npc_data.get(20001).unwrap().clone();
    t.mp_reward = Some(data::npc_data::MpReward {
        value: 53,
        percent: false,
        ticks: 10,
        party: false,
    });
    world.data.npc_data.insert_for_test(t);
    {
        let v = world.objects.get_component_mut::<Vitals>(&3001).unwrap();
        v.max_mp = 1000;
        v.cur_mp = 0.0;
    }
    let mp = |world: &World| world.objects.get_component::<Vitals>(&3001).unwrap().cur_mp;

    crate::game_loop::npc::mp_reward::on_npc_death(&mut world, NPC_OID, 3001);
    let period = data::model::ticks::ms_to_ticks(world.cfg.character.effect_tick_ratio_ms);
    advance_ticks(&mut world, period);
    assert_eq!(mp(&world), 5.0, "one tick: 53 / 10 = 5");
    advance_ticks(&mut world, period * 20);
    assert_eq!(mp(&world), 50.0, "all ten ticks, then it stops");
}

/// `TerrainObject.onAction`: a click on a terrain object is answered with an
/// `ActionFailed` and selects nothing.
#[test]
fn a_terrain_object_cannot_be_selected() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world
        .data
        .npc_data
        .insert_for_test(template(43005, "TerrainObject"));
    add_test_npc(&mut world, NPC_OID, 43005, "TerrainObject", 20, 30, 0, 0);

    handle_action(&mut world, CID, &action_body(NPC_OID, 0));

    assert_eq!(
        crate::game_loop::combat::target::current(&world, PLAYER),
        None,
        "nothing selected"
    );
}
