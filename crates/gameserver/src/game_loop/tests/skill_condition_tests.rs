use super::skills_tests::arm;
use super::*;
use crate::game_loop::skills::cast::handle_request_magic_skill_use;
use crate::game_loop::skills::conditions::check_for_test;
use crate::game_loop::space::position::set_position;
use data::model::components::skills::SkillBook;
use data::model::skill::condition::SkillCondition;
use network::server_packets::sm_ids;

const CID: u32 = 1;
const CASTER: i32 = 5901;

const LONG_SWORD: i32 = 2;
const BONE_DAGGER: i32 = 11;

const SONIC_FOCUS: i32 = 8;
const SONIC_MASTERY: i32 = 992;
const REVIVAL: i32 = 181;

fn dist_world() -> (World, impl Sized, impl Sized, impl Sized) {
    let (mut world, a, b, c) = test_world();
    world.data = dist::game_data_owned();
    (world, a, b, c)
}

fn teach(world: &mut World, skill_id: i32) {
    world.comp_mut::<SkillBook>(CASTER).0.insert(skill_id, 1);
}

fn cast(world: &mut World, skill_id: i32) {
    handle_request_magic_skill_use(world, CID, &magic_skill_use_body(skill_id, false));
    advance_world(world, 30);
}

fn bare_handed_sonic_focus(
    access_level: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, Vec<Vec<u8>>) {
    let (mut world, ..) = dist_world();
    let mut rx = ingame_player_access(&mut world, CID, CASTER, access_level);
    teach(&mut world, SONIC_FOCUS);
    let sent = seen_after(&mut world, &mut rx, |world| cast(world, SONIC_FOCUS));
    (world, rx, sent)
}

#[test]
fn equip_weapon_refuses_the_wrong_weapon_and_bare_hands() {
    let (mut world, mut rx, refused) = bare_handed_sonic_focus(0);
    assert!(
        has_system_message(&refused, sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS),
        "bare-handed Sonic Focus is refused with the generic condition message"
    );
    assert_eq!(world.player(CASTER).charges, 0, "…and builds no Force");

    arm(&mut world, CASTER, BONE_DAGGER);
    drain(&mut rx);
    cast(&mut world, SONIC_FOCUS);
    assert_eq!(
        world.player(CASTER).charges,
        0,
        "a dagger does not satisfy a SWORD/BLUNT/DUAL condition"
    );

    arm(&mut world, CASTER, LONG_SWORD);
    teach(&mut world, SONIC_MASTERY);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, CASTER);
    drain(&mut rx);
    cast(&mut world, SONIC_FOCUS);
    assert_eq!(
        world.player(CASTER).charges,
        1,
        "with a sword equipped the skill lands (level-1 cap is 1 charge)"
    );
}

#[test]
fn op_energy_max_refuses_at_the_cap_with_its_own_message() {
    let (mut world, _a, _b, _c) = dist_world();
    let mut rx = ingame_player_access(&mut world, CID, CASTER, 0);
    teach(&mut world, SONIC_FOCUS);
    arm(&mut world, CASTER, LONG_SWORD);
    world.player_mut(CASTER).charges = 1;

    drain(&mut rx);
    cast(&mut world, SONIC_FOCUS);
    let refused = drain(&mut rx);
    assert!(
        has_system_message(&refused, sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY),
        "the condition's own message"
    );
    assert!(
        has_system_message(&refused, sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS),
        "…then the generic one — Java's `checkCondition` sends both"
    );
    assert_eq!(world.player(CASTER).charges, 1, "no further Force gained");
}

#[test]
fn remain_hp_per_gates_revival_on_the_casters_own_hp() {
    let (mut world, _a, _b, _c) = dist_world();
    let mut rx = ingame_player_access(&mut world, CID, CASTER, 0);
    teach(&mut world, REVIVAL);
    let max_hp = f64::from(pvit(&world, CASTER).max_hp);

    world.vitals_mut(CASTER).cur_hp = max_hp * 0.2;
    drain(&mut rx);
    cast(&mut world, REVIVAL);
    assert!(
        (pvit(&world, CASTER).cur_hp - max_hp * 0.2).abs() < 1.0,
        "above 10 % the cast is refused, HP unchanged: {}",
        pvit(&world, CASTER).cur_hp
    );

    world.vitals_mut(CASTER).cur_hp = max_hp * 0.05;
    drain(&mut rx);
    cast(&mut world, REVIVAL);
    assert!(
        pvit(&world, CASTER).cur_hp > max_hp * 0.5,
        "at 5 % the emergency heal is allowed: {}",
        pvit(&world, CASTER).cur_hp
    );
}

#[test]
fn a_gm_skips_every_skill_condition() {
    let (_world, _rx, packets) = bare_handed_sonic_focus(100);
    assert!(
        !has_system_message(&packets, sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS),
        "a GM is not refused bare-handed"
    );
    assert!(
        has_system_message(&packets, sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY),
        "the cast landed: FocusMomentum ran against a cap of 0"
    );
}

/// The order of the branches matters: several states co-occur and the first
/// decides the message (a rooted player in an olympiad match reads the combat
/// line). 1895 (zone) and 1908 (observer) carry the same text under different
/// ids.
#[test]
fn the_recall_gate_refuses_each_state_with_javas_message_and_order() {
    use crate::game_loop::skills::effects::summoning::check_summon_target_status;
    use commons::system_messages::SmParam;
    use data::model::skill::active_buff::ActiveBuff;
    use data::model::skill::{BuffSlot, effect_flag};

    const MEMBER: i32 = 5921;

    fn world_with_member() -> World {
        let (mut world, _a, _b, _c) = test_world();
        ingame_player_access(&mut world, 2, MEMBER, 0);
        world
    }

    fn flag(world: &mut World, flags: u64) {
        let mut buffs = Buffs::default();
        buffs.0.push(ActiveBuff {
            skill_id: 1,
            slot: BuffSlot::Uncapped,
            effect_flags: flags,
            ..test_buff()
        });
        world.objects.add_components(&MEMBER, buffs);
    }

    let mut world = world_with_member();
    assert!(check_summon_target_status(&world, MEMBER).is_none());

    world.vitals_mut(MEMBER).dead = true;
    assert_eq!(
        check_summon_target_status(&world, MEMBER).map(|(id, _)| id),
        Some(sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED)
    );

    let mut world = world_with_member();
    flag(&mut world, effect_flag::FAKE_DEATH);
    assert_eq!(
        check_summon_target_status(&world, MEMBER).map(|(id, _)| id),
        Some(sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED),
        "fake death blocks the recall too"
    );

    let mut world = world_with_member();
    flag(&mut world, effect_flag::ROOTED);
    start_olympiad_match(&mut world, MEMBER, 999);
    assert_eq!(
        check_summon_target_status(&world, MEMBER).map(|(id, _)| id),
        Some(sm_ids::C1_IS_ENGAGED_IN_COMBAT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED),
        "root wins over the olympiad — Java's branch order, not a precedence rule"
    );

    let mut world = world_with_member();
    start_olympiad_match(&mut world, MEMBER, 999);
    let (id, params) = check_summon_target_status(&world, MEMBER).expect("refused");
    assert_eq!(
        id,
        sm_ids::A_USER_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_USE_SUMMONING_OR_TELEPORTING
    );
    assert!(params.is_empty(), "Java sends this one with no name");

    let mut world = world_with_member();
    world.olympiad.non_class_registers.insert(MEMBER);
    let (id, params) = check_summon_target_status(&world, MEMBER).expect("refused");
    assert_eq!(
        id,
        sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING_2
    );
    assert!(
        matches!(params.first(), Some(SmParam::Text(_))),
        "addString, not addPcName — a real wire difference: {params:?}"
    );

    let mut world = world_with_member();
    world.player_mut(MEMBER).jailed = true;
    let (id, params) = check_summon_target_status(&world, MEMBER).expect("refused");
    assert_eq!(
        id,
        sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING,
        "1895, not the 1908 the observer branch uses"
    );
    assert!(matches!(params.first(), Some(SmParam::Text(_))));

    let mut world = world_with_member();
    world.player_mut(MEMBER).mount_type = 2;
    let (id, params) = check_summon_target_status(&world, MEMBER).expect("refused");
    assert_eq!(
        id,
        sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA
    );
    commons::assert_empty!(params);

    let mut world = world_with_member();
    world.player_mut(MEMBER).mount_type = 1;
    assert!(
        check_summon_target_status(&world, MEMBER).is_none(),
        "only the wyvern is `isFlyingMounted()`"
    );
}

/// The toll is charged to the target before the prompt, so declining still
/// costs the item.
#[test]
fn summon_friend_charges_the_target_prompts_them_and_teleports_on_accept() {
    use crate::game_loop::skills::effects::summoning::{accept_summon_request, call_pc_player};

    use network::server_packets::opcodes;

    const TARGET: i32 = 5931;
    const TCID: u32 = 2;
    const CRYSTAL: i32 = 8615;

    let build = |crystals: i64| {
        let (mut world, _a, _b, _c) = dist_world();
        let crx = ingame_player_access(&mut world, CID, CASTER, 0);
        let trx = ingame_player_access(&mut world, TCID, TARGET, 0);
        if crystals > 0 {
            let mut inv = world.bag(TARGET).clone();
            inv.add_item(&world.data.item_data, 0x7700_0000, CRYSTAL, crystals);
            world.objects.add_components(&TARGET, inv);
        }
        set_position(&mut world, CASTER, (15_000, 15_000, -2_000));
        (world, crx, trx)
    };
    let at_caster = |w: &World| {
        let p = w.position(TARGET);
        let o = w.cfg.character.teleport_offset();
        (p.x - 15_000).abs() <= o && (p.y - 15_000).abs() <= o
    };
    let prompted = |packets: &[Vec<u8>]| packets.iter().any(|p| p[0] == opcodes::CONFIRM_DLG);

    let (mut world, _crx, mut trx) = build(0);
    drain(&mut trx);
    call_pc_player(&mut world, CASTER, TARGET, CRYSTAL, 1);
    let out = drain(&mut trx);
    assert!(
        has_system_message(&out, sm_ids::S1_IS_REQUIRED_FOR_SUMMONING),
        "the *target* is told they are short, not the summoner"
    );
    assert!(!prompted(&out), "and nothing is asked of them");

    let (mut world, _crx, mut trx) = build(1);
    drain(&mut trx);
    call_pc_player(&mut world, CASTER, TARGET, CRYSTAL, 1);
    let out = drain(&mut trx);
    assert!(prompted(&out), "the target is asked");
    assert_eq!(
        world.bag(TARGET).count_of(CRYSTAL),
        0,
        "and paid before answering — declining does not refund"
    );
    assert!(!at_caster(&world), "nobody has moved yet");

    assert!(accept_summon_request(&mut world, TARGET, CASTER + 99, true));
    assert!(
        !at_caster(&world),
        "the echoed requester id has to match the stashed summoner"
    );

    // The request is consumed either way, so a stale prompt cannot be replayed.
    assert!(!accept_summon_request(&mut world, TARGET, CASTER, true));
    assert!(!at_caster(&world));

    let (mut world, _crx, _trx) = build(1);
    call_pc_player(&mut world, CASTER, TARGET, CRYSTAL, 1);
    assert!(accept_summon_request(&mut world, TARGET, CASTER, true));
    assert!(at_caster(&world), "yes teleports them to the cast site");

    let (mut world, _crx, _trx) = build(1);
    call_pc_player(&mut world, CASTER, TARGET, CRYSTAL, 1);
    assert!(accept_summon_request(&mut world, TARGET, CASTER, false));
    assert!(!at_caster(&world), "no means no");
}

fn light_world() -> World {
    with_caster(cast_test_world().0, CASTER).0
}

#[test]
fn op_mainjob_wants_the_base_class() {
    let mut world = light_world();
    let conds = [SkillCondition::OpMainjob];

    assert!(check_for_test(&world, CASTER, CASTER, &conds));
    world.player_mut(CASTER).class_index = 1;
    assert!(
        !check_for_test(&world, CASTER, CASTER, &conds),
        "a subclass is not the main job"
    );
}

#[test]
fn cannot_use_in_transform_reads_the_id_when_it_has_one() {
    let mut world = light_world();
    let any = [SkillCondition::CannotUseInTransform { transform_id: 0 }];
    let one = [SkillCondition::CannotUseInTransform { transform_id: 111 }];

    assert!(check_for_test(&world, CASTER, CASTER, &any));
    assert!(check_for_test(&world, CASTER, CASTER, &one));

    world.player_mut(CASTER).transform_id = 111;
    assert!(!check_for_test(&world, CASTER, CASTER, &any), "transformed");
    assert!(!check_for_test(&world, CASTER, CASTER, &one), "that one");

    world.player_mut(CASTER).transform_id = 112;
    assert!(
        check_for_test(&world, CASTER, CASTER, &one),
        "a different transformation passes the id-scoped gate"
    );
}

#[test]
fn op_pledge_wants_a_clan_of_that_level() {
    let mut world = light_world();
    let conds = [SkillCondition::OpPledge { level: 5 }];

    assert!(
        !check_for_test(&world, CASTER, CASTER, &conds),
        "clanless: refused"
    );

    let mut clan = test_clan(77, CASTER);
    clan.level = 4;
    world.clans.insert(77, clan);
    world.player_mut(CASTER).clan_id = 77;
    assert!(
        !check_for_test(&world, CASTER, CASTER, &conds),
        "level 4 is below 5"
    );

    world.clans.get_mut(&77).unwrap().level = 5;
    assert!(check_for_test(&world, CASTER, CASTER, &conds));
}

#[test]
fn op_check_residence_reads_the_clans_hall() {
    let mut world = light_world();
    let within = [SkillCondition::OpCheckResidence {
        residence_ids: vec![36, 37],
        is_within: true,
    }];
    let without = [SkillCondition::OpCheckResidence {
        residence_ids: vec![36, 37],
        is_within: false,
    }];

    // No clan at all is refused both ways, whatever `isWithin` says.
    assert!(!check_for_test(&world, CASTER, CASTER, &within));
    assert!(!check_for_test(&world, CASTER, CASTER, &without));

    world.clan_halls.insert(36, hall(36, 77, (0, 0, 0)));
    world.clans.insert(77, test_clan(77, 0));
    world.player_mut(CASTER).clan_id = 77;
    assert!(check_for_test(&world, CASTER, CASTER, &within), "owns 36");
    assert!(!check_for_test(&world, CASTER, CASTER, &without));

    world.clan_halls.clear();
    world.clan_halls.insert(51, hall(51, 77, (0, 0, 0)));
    assert!(!check_for_test(&world, CASTER, CASTER, &within));
    assert!(check_for_test(&world, CASTER, CASTER, &without));
}

/// `CanSummonSkillCondition` bails on **spawn protection** before anything else:
///
/// ```java
/// if ((player == null) || player.isSpawnProtected() || player.isTeleportProtected())
/// {
///     return false;
/// }
/// ```
///
/// This dist ships `PlayerSpawnProtection = 600`, so there is a ten-minute
/// window after entering the world in which no summon may be cast — until the
/// character takes a deliberate action, which is what clears it. Twenty-four
/// learnable skills sit behind `CanSummon`, i.e. every summon in the game.
///
/// (`isTeleportProtected()` is not modelled because `PlayerTeleportProtection`
/// is **0** here, so that window never arms.)
#[test]
fn can_summon_is_refused_while_spawn_protected() {
    let mut world = light_world();
    let conds = [SkillCondition::CanSummon];

    assert!(
        check_for_test(&world, CASTER, CASTER, &conds),
        "unprotected, the summon is allowed"
    );

    world.cfg.character.player_spawn_protection = 600;
    crate::game_loop::combat::spawn_protection::arm(&mut world, CASTER);
    assert!(
        crate::game_loop::combat::spawn_protection::is_protected(&world, CASTER),
        "the fixture's config has to actually arm the window"
    );
    assert!(
        !check_for_test(&world, CASTER, CASTER, &conds),
        "spawn-protected, Java returns before every other test"
    );

    world.player_mut(CASTER).spawn_protect_end_tick = 0;
    assert!(check_for_test(&world, CASTER, CASTER, &conds));
}

#[test]
fn can_summon_pet_refuses_each_blocked_state_with_its_own_line() {
    use data::model::components::commerce::{EnchantRequest, Trade};
    use data::model::components::summons::SummonRef;
    let (mut world, ..) = dist_world();
    let _rx = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let skill = Skill {
        conditions: vec![SkillCondition::CanSummonPet],
        ..Default::default()
    };
    let refusal = |world: &World| {
        let r = crate::game_loop::skills::conditions::check_cast(world, CASTER, &skill, CASTER);
        r.is_err().then(|| refusal_sms(&r))
    };
    let set_player = |world: &mut World, change: fn(&mut Player)| {
        change(world.player_mut(CASTER));
    };
    let trading = [sm_ids::YOU_CANNOT_SUMMON_DURING_A_TRADE_OR_WHILE_USING_A_PRIVATE_STORE];
    assert_eq!(refusal(&world), None, "clear");

    add_test_npc(&mut world, NPC_OID, 12077, "Pet", 1, 50, 0, 0);
    world.objects.add_components(
        &CASTER,
        SummonRef {
            servitors: Vec::new(),
            pet: Some(NPC_OID),
        },
    );
    assert_eq!(
        refusal(&world),
        Some(vec![
            sm_ids::YOU_MAY_NOT_SUMMON_MULTIPLE_PETS_AT_THE_SAME_TIME
        ]),
        "a pet is out"
    );
    world.objects.remove_component::<SummonRef>(&CASTER);

    world.objects.add_components(&CASTER, Trade::default());
    assert_eq!(refusal(&world), Some(trading.to_vec()), "trading");
    world.objects.remove_component::<Trade>(&CASTER);
    world
        .objects
        .add_components(&CASTER, EnchantRequest::default());
    assert_eq!(refusal(&world), Some(trading.to_vec()), "enchanting");
    world.objects.remove_component::<EnchantRequest>(&CASTER);
    set_player(&mut world, |p| p.store_type = 1);
    assert_eq!(refusal(&world), Some(trading.to_vec()), "a store");
    set_player(&mut world, |p| p.store_type = 0);

    set_player(&mut world, |p| p.teleporting = true);
    assert_eq!(refusal(&world), Some(Vec::new()), "teleporting");
    set_player(&mut world, |p| {
        p.teleporting = false;
        p.mount_type = 1;
    });
    assert_eq!(refusal(&world), Some(Vec::new()), "mounted");
    set_player(&mut world, |p| p.mount_type = 0);
    assert_eq!(refusal(&world), None, "clear again");

    combat::refresh_attack_stance(&mut world, CASTER);
    assert_eq!(
        refusal(&world),
        Some(vec![sm_ids::YOU_CANNOT_SUMMON_DURING_COMBAT]),
        "in combat"
    );
}
