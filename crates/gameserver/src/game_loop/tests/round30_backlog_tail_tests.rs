//! Round 30 backlog, arrival/UserInfo tail
//! (`parity-audit-2026-12-24-round30-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock.

use super::*;
use crate::enums::UserInfoType;
use crate::model::components::stats::ExpertisePenalty;
use crate::model::inventory::{Inventory, OpenSlots};
use crate::model::movement::MoveData;
use crate::network::server_packets::opcodes;

const ME: i32 = 30_101;
const MOB: i32 = 30_301;
const MOB_ID: i32 = 93_001;
const ETC_STATUS_UPDATE: u8 = 0xF9;

// --- §1: the movement tick's arrival is `onActionArrived` -------------------

/// A mob standing at (300, 0) on the last few units of a leg toward (290, 0),
/// in the MOVE_TO intention, with a `moveToPawn` offset on `ME`. Its own think
/// is held off so nothing re-chases after the arrival.
fn mob_on_a_chase_leg(world: &mut World) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    world.objects.add_components(
        &MOB,
        Movement(MoveData {
            start_x: 300,
            dest_x: 290,
            start_tick: world.tick,
            total_ticks: 1,
            speed: 100.0,
            ..Default::default()
        }),
    );
    let ai = world.objects.get_component_mut::<NpcAi>(&MOB).unwrap();
    ai.intention = NpcIntention::MoveTo;
    ai.target = ME;
    ai.pawn_offset = 40;
    ai.thinking = true;
}

fn run_until_arrived(world: &mut World) {
    for _ in 0..20 {
        world.tick += 1;
        visibility::movement_tick(world);
        if !world.objects.has_component::<Movement>(&MOB) {
            return;
        }
    }
    panic!("the mob never arrived");
}

/// `clientStoppedMoving`: the end of a direct chase leg zeroes the offset and
/// broadcasts `StopMove`, after `updatePosition`'s arrival `MoveToLocation`.
#[test]
fn a_chase_leg_ending_on_the_movement_tick_sends_stop_move() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    mob_on_a_chase_leg(&mut world);
    drain(&mut rx);

    run_until_arrived(&mut world);

    let ai = world.objects.get_component::<NpcAi>(&MOB).unwrap();
    assert_eq!(ai.pawn_offset, 0);
    assert_eq!(ai.intention, NpcIntention::Active);
    let pkts = drain(&mut rx);
    let arrival = pkts
        .iter()
        .position(|p| is_for(p, opcodes::MOVE_TO_LOCATION, MOB))
        .expect("arrival MoveToLocation");
    let stop = pkts
        .iter()
        .position(|p| is_for(p, opcodes::STOP_MOVE, MOB))
        .expect("StopMove");
    assert!(arrival < stop);
}

/// `notifyAction(ARRIVED)` skips `onActionArrived` while the NPC casts: the
/// intention stays MOVE_TO, the offset stays set and no `StopMove` goes out.
#[test]
fn a_casting_npc_ignores_its_movement_tick_arrival() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    mob_on_a_chase_leg(&mut world);
    world.objects.add_components(
        &MOB,
        crate::model::components::combat::Casting(crate::model::CastState {
            skill_id: 4001,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: ME,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            item_potion: false,
            targets: None,
            shift: false,
        }),
    );
    drain(&mut rx);

    run_until_arrived(&mut world);

    let ai = world.objects.get_component::<NpcAi>(&MOB).unwrap();
    assert_eq!(ai.pawn_offset, 40);
    assert_eq!(ai.intention, NpcIntention::MoveTo);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_for(p, opcodes::STOP_MOVE, MOB))
    );
}

// --- §2: the expertise and weight refreshes' UserInfo ----------------------

/// The `UserInfo` mask bytes for SLOTS + ENCHANTLEVEL and `blocks`.
fn mask_of(blocks: &[UserInfoType]) -> [u8; 3] {
    let mut mask = [0u8; 3];
    for t in [UserInfoType::Slots, UserInfoType::EnchantLevel]
        .iter()
        .chain(blocks)
    {
        let i = t.mask();
        mask[i / 8] |= 0x80 >> (i % 8);
    }
    mask
}

fn user_info_masks(pkts: &[Vec<u8>]) -> Vec<(usize, [u8; 3])> {
    pkts.iter()
        .enumerate()
        .filter(|(_, p)| p[0] == crate::network::user_info::OPCODE_USER_INFO)
        .map(|(i, p)| (i, p[11..14].try_into().unwrap()))
        .collect()
}

fn char_info_pending(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.char_info_pending)
}

/// `refreshExpertisePenalty`: the 6209 `addSkill` → `recalculateStats(true)`
/// sends the masked `UserInfo` (pAtk, accuracy, crit → STATS; atk. speed →
/// MULTIPLIER + STATS) and `CharInfo`, then `EtcStatusUpdate`; no full one.
#[test]
fn a_grade_penalty_sends_the_masked_user_info() {
    const PLAYER: i32 = 30_001;
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    world
        .objects
        .add_components(&PLAYER, ExpertisePenalty::default());
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        // A D-grade Bastard Sword on an expertise-less character.
        inv.add_item(&data.item_data, 70_001, 69, 1);
        inv.equip_item(&data.item_data, 70_001, OpenSlots::BEFORE_ENTER_WORLD);
    }
    drain(&mut rx);

    crate::game_loop::skills::expertise::refresh_expertise_penalty(&mut world, PLAYER);

    let pkts = drain(&mut rx);
    let masks = user_info_masks(&pkts);
    assert_eq!(masks.len(), 1, "one UserInfo");
    assert_eq!(
        masks[0].1,
        mask_of(&[UserInfoType::Stats, UserInfoType::Multiplier])
    );
    let etc = pkts
        .iter()
        .position(|p| p[0] == ETC_STATUS_UPDATE)
        .expect("EtcStatusUpdate");
    assert!(masks[0].0 < etc);
    assert!(char_info_pending(&world, PLAYER), "onlookers get CharInfo");
}

/// `refreshOverloaded(true)`: the 4270 `addSkill` → `recalculateStats(true)`
/// sends the masked `UserInfo` (speed → MULTIPLIER), then `EtcStatusUpdate`
/// and `broadcastUserInfo()`'s full one with `CharInfo`.
#[test]
fn a_weight_band_sends_the_masked_then_the_full_user_info() {
    const PLAYER: i32 = 30_002;
    const BRICK: i32 = 9600;
    let (mut world, ..) = cast_test_world();
    let mut t = crate::data::item_data::template::ItemTemplate::default();
    t.item_id = BRICK;
    t.name = "Brick".into();
    t.weight = 1000;
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    world.data.skill_data = dist::skills_owned();
    world.data.stat_bonus = crate::data::StatBonus::load_from(crate::data::DIST_GAME).into();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let max = crate::game_loop::stats::weight::max_load(&world, PLAYER);
    {
        let World { data, objects, .. } = &mut world;
        // Past the limit: band 4, `Speed -100%`.
        objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap()
            .add_item(&data.item_data, 7_400_001, BRICK, max as i64 / 1000 + 1);
    }
    drain(&mut rx);

    crate::game_loop::stats::weight::refresh_weight_penalty(&mut world, PLAYER);

    let pkts = drain(&mut rx);
    let masks = user_info_masks(&pkts);
    let full = mask_of(&UserInfoType::VALUES);
    assert_eq!(masks.len(), 2, "the masked UserInfo, then the full one");
    let multiplier = mask_of(&[UserInfoType::Multiplier]);
    assert!(masks[0].1 != full);
    assert!(
        (0..3).all(|i| masks[0].1[i] & multiplier[i] == multiplier[i]),
        "the speed block"
    );
    assert_eq!(masks[1].1, full);
    let etc = pkts
        .iter()
        .position(|p| p[0] == ETC_STATUS_UPDATE)
        .expect("EtcStatusUpdate");
    assert!(masks[0].0 < etc && etc < masks[1].0);
    assert!(char_info_pending(&world, PLAYER), "onlookers get CharInfo");
}
