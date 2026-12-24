//! The off-chronicle tail of `<condition>` names, and conditions on a summon's
//! owner-ordered cast. The handlers are small, so each is checked directly through
//! `conditions::check_for_test`; the summon half goes through `npc::cast`.

use super::*;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::npc::cast::cast_checked;
use crate::game_loop::skills::conditions::check_for_test;
use crate::model::components::skills::{Buffs, SkillBook};
use crate::model::siege::{Siege, SiegeClanType};
use crate::model::skill::condition::SkillCondition as C;
use crate::model::skill::{AffectType, Skill};
use crate::network::server_packets::sm_ids;

const CID: u32 = 1;
const CASTER: i32 = 2001;
const OTHER: i32 = 2002;
const MOB: i32 = NPC_OID + 30;

/// A caster, a second player 100 units off, and a monster 300 units off.
fn world() -> World {
    let (mut world, _db, _l) = cast_test_world();
    let _ = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _ = ingame_caster(&mut world, 2, OTHER, 100, 0);
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 300, 0, 0);
    world
}

fn player_mut(world: &mut World, oid: i32) -> &mut Player {
    world.objects.get_component_mut::<Player>(&oid).unwrap()
}

fn passes(world: &World, target: i32, cond: C) -> bool {
    check_for_test(world, CASTER, target, &[cond])
}

/// The real skill data now builds these instead of dropping them.
#[test]
fn dist_carriers_build_their_conditions() {
    let skills = dist::skills();
    let conds = |id: i32| skills.get(id, 1).expect("skill").conditions.clone();

    assert!(conds(2003).contains(&C::NotOnAirShip), "Squash Seed");
    assert!(conds(5110).contains(&C::InsideSiegeZone), "Cannon Fodder");
    assert!(
        conds(6642)
            .iter()
            .any(|c| matches!(c, C::CheckCastRange { .. })),
        "Dash"
    );
    assert!(
        conds(5413).contains(&C::OpNeedAgathion),
        "an agathion trick"
    );
    assert!(
        conds(2444).iter().any(|c| matches!(
            c,
            C::CheckClass {
                class_id: Some(_),
                affect: AffectType::Caster,
                is_within: false
            }
        )),
        "Fighter's Will — not for the mage classes"
    );
}

/// `OpNeedAgathion`: a player caster with an agathion out.
#[test]
fn op_need_agathion_wants_one_out() {
    let mut world = world();
    assert!(!passes(&world, 0, C::OpNeedAgathion));
    world
        .objects
        .get_component_mut::<crate::model::Player>(&CASTER)
        .unwrap()
        .agathion_id = 13553;
    assert!(passes(&world, 0, C::OpNeedAgathion));
    assert!(!check_for_test(&world, MOB, 0, &[C::OpNeedAgathion]));
}

#[test]
fn constants_and_caster_kind() {
    let world = world();
    assert!(passes(&world, 0, C::Constant { passes: true }));
    assert!(!passes(&world, 0, C::Constant { passes: false }));
    assert!(passes(&world, 0, C::NotOnAirShip));
    assert!(
        !check_for_test(&world, MOB, 0, &[C::NotOnAirShip]),
        "Java's `caster.isPlayer() &&` leg"
    );
}

/// `OpCheckAbnormal`: type and minimum level, wanted or unwanted, on either
/// end of the cast.
#[test]
fn check_abnormal_reads_type_and_level() {
    let mut world = world();
    let mut buff = test_buff();
    buff.abnormal_type = "VP_UP".into();
    buff.abnormal_level = 5;
    world.objects.add_components(&OTHER, Buffs(vec![buff]));

    let cond = |level: i32, has_abnormal: bool, affect: AffectType| C::CheckAbnormal {
        abnormal_type: "VP_UP".into(),
        level,
        has_abnormal,
        affect,
    };
    assert!(passes(&world, OTHER, cond(5, true, AffectType::Target)));
    assert!(!passes(&world, OTHER, cond(6, true, AffectType::Target)));
    assert!(passes(&world, OTHER, cond(6, false, AffectType::Target)));
    assert!(!passes(&world, OTHER, cond(5, true, AffectType::Caster)));
    assert!(passes(&world, OTHER, cond(5, false, AffectType::Caster)));
    assert!(
        !passes(&world, 0, cond(5, false, AffectType::Target)),
        "no target, no answer"
    );
    assert!(!passes(&world, OTHER, cond(5, true, AffectType::Both)));
}

#[test]
fn class_and_skill_checks() {
    let mut world = world();
    player_mut(&mut world, CASTER).class_id = 52;
    player_mut(&mut world, OTHER).class_id = 10;

    let class = |id: i32, is_within: bool| C::CheckClass {
        class_id: Some(id),
        affect: AffectType::Caster,
        is_within,
    };
    assert!(passes(&world, 0, class(52, true)));
    assert!(!passes(&world, 0, class(10, true)));
    assert!(passes(&world, 0, class(10, false)));
    assert!(!passes(
        &world,
        0,
        C::CheckClass {
            class_id: None,
            affect: AffectType::Caster,
            is_within: true
        }
    ));

    let list = |affect: AffectType, is_within: bool| C::CheckClassList {
        class_ids: vec![10, 11],
        affect,
        is_within,
    };
    assert!(!passes(&world, OTHER, list(AffectType::Caster, true)));
    assert!(passes(&world, OTHER, list(AffectType::Caster, false)));
    assert!(passes(&world, OTHER, list(AffectType::Target, true)));
    assert!(
        !passes(&world, MOB, list(AffectType::Target, false)),
        "not a player"
    );

    world
        .objects
        .get_component_mut::<SkillBook>(&CASTER)
        .unwrap()
        .0
        .insert(9100, 1);
    let knows = |ids: Vec<i32>| C::CheckSkillList {
        skill_ids: ids,
        affect: AffectType::Caster,
    };
    assert!(passes(&world, 0, knows(vec![1, 9100])));
    assert!(!passes(&world, 0, knows(vec![1, 2])));
}

#[test]
fn player_state_checks() {
    let mut world = world();
    assert!(passes(&world, 0, C::NotCursed));
    assert!(passes(&world, 0, C::NotOlympiad));
    assert!(!passes(&world, 0, C::Subjob));
    assert!(!passes(
        &world,
        0,
        C::PkCount {
            affect: AffectType::Caster
        }
    ));
    assert!(!passes(&world, 0, C::HaveSummon));
    assert!(passes(&world, 0, C::VitalityRoom { amount: 1000 }));
    assert!(!passes(
        &world,
        0,
        C::VitalityRoom {
            amount: crate::model::MAX_VITALITY_POINTS + 1
        }
    ));
    assert!(passes(&world, 0, C::CanSummonMulti { summon_points: 0 }));
    assert!(
        !passes(&world, 0, C::CanSummonMulti { summon_points: 1 }),
        "no Superior Summon Mastery, no summon points to spend"
    );

    {
        let p = player_mut(&mut world, CASTER);
        p.cursed_weapon_equipped_id = 8190;
        p.class_index = 1;
        p.pk_kills = 3;
    }
    assert!(!passes(&world, 0, C::NotCursed));
    assert!(passes(&world, 0, C::Subjob));
    assert!(passes(
        &world,
        0,
        C::PkCount {
            affect: AffectType::Caster
        }
    ));
    assert!(!passes(
        &world,
        OTHER,
        C::PkCount {
            affect: AffectType::Target
        }
    ));
}

#[test]
fn target_and_place_checks() {
    let mut world = world();

    // Clan.
    assert!(!passes(&world, OTHER, C::TargetMyPledge), "no clan at all");
    player_mut(&mut world, CASTER).clan_id = 88;
    player_mut(&mut world, OTHER).clan_id = 88;
    assert!(passes(&world, OTHER, C::TargetMyPledge));
    assert!(!passes(&world, MOB, C::TargetMyPledge));

    // Private store: only a player with one open is refused.
    assert!(passes(&world, OTHER, C::TargetNoPrivateStore));
    assert!(passes(&world, MOB, C::TargetNoPrivateStore));
    assert!(passes(&world, 0, C::TargetNoPrivateStore));
    player_mut(&mut world, OTHER).store_type = 1;
    assert!(!passes(&world, OTHER, C::TargetNoPrivateStore));

    // Minimum distance: 100 away is not 200 away.
    assert!(passes(&world, OTHER, C::CheckCastRange { distance: 100 }));
    assert!(!passes(&world, OTHER, C::CheckCastRange { distance: 200 }));
    assert!(passes(&world, MOB, C::CheckCastRange { distance: 200 }));
    assert!(!passes(&world, 0, C::CheckCastRange { distance: 0 }));

    // Peace zone, both polarities.
    assert!(!passes(&world, 0, C::PeaceZone { inside: true }));
    assert!(passes(&world, 0, C::PeaceZone { inside: false }));
    insert_zone(&mut world, ZoneKind::Peace, -50, 50, -50, 50);
    assert!(passes(&world, 0, C::PeaceZone { inside: true }));
    assert!(!passes(&world, 0, C::PeaceZone { inside: false }));

    // Crt effect: an NPC target whose template allows it.
    assert!(passes(&world, MOB, C::CheckCrtEffect));
    assert!(!passes(&world, OTHER, C::CheckCrtEffect));
    let mut t = world.data.npc_data.get(20001).cloned().unwrap();
    t.ex_crt_effect = false;
    world.data.npc_data.insert_for_test(t);
    assert!(!passes(&world, MOB, C::CheckCrtEffect));
}

/// `OpInSiege` and the siege-zone trio, for a player and for an NPC — the
/// latter has no cached zone flags and is placed by position.
#[test]
fn siege_checks_follow_the_running_siege() {
    let mut world = world();
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.castles = vec![castle_row(3, "Giran")];
    let mut siege = Siege::new(3);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);

    let in_siege = C::InSiege {
        residence_ids: vec![3],
    };
    assert!(!passes(&world, 0, in_siege.clone()), "not started");
    assert!(!check_for_test(&world, MOB, 0, &[C::InsideSiegeZone]));

    world.sieges.get_mut(&3).unwrap().in_progress = true;
    assert!(passes(&world, 0, in_siege));
    assert!(!passes(
        &world,
        0,
        C::InSiege {
            residence_ids: vec![5]
        }
    ));
    assert!(
        check_for_test(&world, MOB, 0, &[C::InsideSiegeZone]),
        "a siege machine standing in the live zone"
    );
}

/// Java evaluates `<conditions>` in `Player.useMagic` and `Summon.useMagic`
/// only. A summon's owner-ordered rush wants its run-up; the same skill from a
/// monster's AI or a script (`doCast`) is not conditioned at all.
#[test]
fn only_an_owner_ordered_cast_obeys_skill_conditions() {
    use crate::game_loop::npc::cast::cast_ordered_by_owner;

    let mut world = world();
    let rush = Skill {
        id: 9300,
        level: 1,
        conditions: vec![C::CheckCastRange { distance: 200 }],
        ..Default::default()
    };
    let near = MOB + 1;
    add_test_npc(&mut world, near, 20001, "Monster", 5, 50, 0, 0);
    let also_near = MOB + 2;
    add_test_npc(&mut world, also_near, 20001, "Monster", 5, 50, 50, 0);

    assert!(
        cast_ordered_by_owner(&mut world, MOB, CASTER, &rush),
        "300 units is far enough"
    );
    assert!(
        !cast_ordered_by_owner(&mut world, near, CASTER, &rush),
        "50 units is not"
    );
    assert!(
        cast_checked(&mut world, also_near, CASTER, &rush),
        "a script's or the AI's cast has no such gate"
    );
}

/// `OpNotAffectedBySkill`: Shield Charge (10008) is refused under Two-Hand
/// Stance (10244). With a level set, a lower level of the buff still passes.
#[test]
fn not_affected_by_skill_refuses_while_the_buff_is_on() {
    let skills = dist::skills();
    let cond = C::NotAffectedBySkill {
        skill_id: 10244,
        skill_level: -1,
    };
    assert!(skills.get(10008, 1).unwrap().conditions.contains(&cond));

    let mut world = world();
    assert!(passes(&world, CASTER, cond.clone()));
    give_flag_buff(&mut world, CASTER, 10244, 0);
    assert!(!passes(&world, CASTER, cond));
    assert!(passes(
        &world,
        CASTER,
        C::NotAffectedBySkill {
            skill_id: 10244,
            skill_level: 2,
        }
    ));
}

// ---------------------------------------------------------------------------
// Parity round 10 (`parity-audit-2026-12-23-round10-skill-conditions.md`)
// ---------------------------------------------------------------------------

/// The message a condition sends on its own behalf, through the real
/// `Skill.checkCondition` entry point: `None` = it passed, `Some(None)` = a
/// silent refusal, `Some(Some(id))` = refused with that system message.
fn refusal_sm(world: &World, target: i32, cond: C) -> Option<Option<i16>> {
    use crate::game_loop::skills::conditions::{RefusalLine, check_cast};
    let skill = Skill {
        id: 9400,
        level: 1,
        conditions: vec![cond],
        ..Default::default()
    };
    match check_cast(world, CASTER, &skill, target) {
        Ok(()) => None,
        Err(r) => Some(match r.0 {
            Some(RefusalLine::Sm(id)) | Some(RefusalLine::SmPc(id, _)) => Some(id),
            _ => None,
        }),
    }
}

/// A servitor of `owner` standing next to the caster.
fn add_servitor(world: &mut World, oid: i32, owner: i32) {
    use crate::model::components::summons::ServitorOf;
    add_test_npc(world, oid, 12077, "Servitor", 5, 50, 50, 0);
    world.objects.add_components(
        &oid,
        ServitorOf {
            owner_object_id: owner,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
}

fn kill(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .dead = true;
}

/// `OpBlink`: BACK is course 0 and FRONT course 180 (added to `π + heading`),
/// and the range is padded by 15. The port had the two directions swapped.
#[test]
fn op_blink_reads_javas_course_and_padding() {
    let skills = dist::skills();
    let conds = |id: i32| skills.get(id, 1).expect("skill").conditions.clone();
    assert!(
        conds(1448).contains(&C::Blink {
            angle: 0,
            range: 415
        }),
        "Blink: BACK 400"
    );
    assert!(
        conds(628).contains(&C::Blink {
            angle: 180,
            range: 515
        }),
        "Warp: FRONT 500"
    );
}

/// `CanTransform` with a flying `transformId` (Aura Bird - Falcon, 8) is
/// refused east of `World.GRACIA_MAX_X` with Java's text line.
#[test]
fn a_flying_form_transforms_only_in_gracia() {
    use crate::game_loop::skills::conditions::{RefusalLine, check_cast};
    let mut world = world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME).into();
    let skill = Skill {
        id: 9401,
        level: 1,
        conditions: vec![C::CanTransform { transform_id: 8 }],
        ..Default::default()
    };
    assert!(matches!(
        check_cast(&world, CASTER, &skill, CASTER),
        Err(crate::game_loop::skills::conditions::Refusal(Some(RefusalLine::Text(t))))
            if t == "You cannot transform in this location."
    ));
    assert!(
        passes(&world, CASTER, C::CanTransform { transform_id: -1 }),
        "no transformId, no location leg"
    );
    world
        .objects
        .get_component_mut::<Position>(&CASTER)
        .unwrap()
        .x = -170_000;
    assert!(passes(&world, CASTER, C::CanTransform { transform_id: 8 }));
}

/// `OpCallPc`: a dead player target names them, an event entrant and a
/// flying form are refused with the area line, and the Broadcasting Tower
/// counts as observing.
#[test]
fn call_pc_follows_javas_ladder() {
    let mut world = world();
    assert_eq!(refusal_sm(&world, OTHER, C::CallPc), None);

    kill(&mut world, OTHER);
    assert_eq!(
        refusal_sm(&world, OTHER, C::CallPc),
        Some(Some(
            sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED
        ))
    );
    assert_eq!(refusal_sm(&world, CASTER, C::CallPc), None);

    player_mut(&mut world, CASTER).on_event = true;
    assert_eq!(
        refusal_sm(&world, CASTER, C::CallPc),
        Some(Some(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA
        ))
    );
    player_mut(&mut world, CASTER).on_event = false;

    player_mut(&mut world, CASTER).transform_flying = true;
    assert_eq!(
        refusal_sm(&world, CASTER, C::CallPc),
        Some(Some(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA
        ))
    );
    player_mut(&mut world, CASTER).transform_flying = false;

    world.objects.add_components(
        &CASTER,
        crate::model::components::player::Observing {
            return_pos: (0, 0, 0),
        },
    );
    assert_eq!(refusal_sm(&world, CASTER, C::CallPc), Some(None));
    assert!(
        !passes(&world, 0, C::CanSummonCubic),
        "the Broadcasting Tower is observer mode too"
    );
}

/// `OpInstantzone` / `OpNotInstantzone` read the caster's instance; they
/// used to be pinned as if nobody were ever in one.
#[test]
fn instance_zone_conditions_read_the_casters_instance() {
    let mut world = world();
    let inside = C::Instantzone { instance_id: 112 };
    assert!(!passes(&world, 0, inside.clone()));
    assert!(passes(&world, 0, C::NotInstantzone));

    let id = world.instances.create(112);
    world
        .objects
        .add_components(&CASTER, crate::model::components::space::InstanceId(id));
    assert!(passes(&world, 0, inside));
    assert!(!passes(&world, 0, C::Instantzone { instance_id: 113 }));
    assert!(!passes(&world, 0, C::NotInstantzone));
}

/// `TargetMyParty` on a summon asks about its owner, and `ConsumeBody`
/// takes a dead summon as well as a dead monster.
#[test]
fn summons_count_as_their_owners_party_and_as_corpses() {
    const SUMMON: i32 = NPC_OID + 40;
    let mut world = world();
    add_servitor(&mut world, SUMMON, OTHER);
    let party = C::TargetMyParty { include_me: false };
    assert!(!passes(&world, SUMMON, party.clone()), "no party");

    world.objects.add_components(&CASTER, PartyRef(1));
    world.objects.add_components(&OTHER, PartyRef(1));
    assert!(passes(&world, SUMMON, party.clone()));
    assert!(!passes(&world, MOB, party));

    let own = NPC_OID + 41;
    add_servitor(&mut world, own, CASTER);
    assert!(
        !passes(&world, own, C::TargetMyParty { include_me: false }),
        "my own summon is me"
    );
    assert!(passes(&world, own, C::TargetMyParty { include_me: true }));

    assert!(!passes(&world, SUMMON, C::ConsumeBody));
    kill(&mut world, SUMMON);
    assert!(passes(&world, SUMMON, C::ConsumeBody));
}

/// `CanSummonSiegeGolem` answers `INVALID_TARGET` for a siege that is not
/// running and for a clan that is not attacking.
#[test]
fn siege_golem_refusals_name_the_target() {
    let mut world = world();
    assert_eq!(
        refusal_sm(&world, 0, C::CanSummonSiegeGolem),
        Some(None),
        "no castle here"
    );
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    world.castles = vec![castle_row(3, "Giran")];
    let mut siege = Siege::new(3);
    siege.add_clan(700, SiegeClanType::Attacker);
    world.sieges.insert(3, siege);
    player_mut(&mut world, CASTER).clan_id = 701;

    assert_eq!(
        refusal_sm(&world, 0, C::CanSummonSiegeGolem),
        Some(Some(sm_ids::INVALID_TARGET)),
        "not started"
    );
    world.sieges.get_mut(&3).unwrap().in_progress = true;
    assert_eq!(
        refusal_sm(&world, 0, C::CanSummonSiegeGolem),
        Some(Some(sm_ids::INVALID_TARGET)),
        "not an attacker"
    );
    player_mut(&mut world, CASTER).clan_id = 700;
    assert_eq!(refusal_sm(&world, 0, C::CanSummonSiegeGolem), None);
}

/// The small legs: `OpSkillAcquire` with no target, `OpAlignment` `BOTH`,
/// `CannotUseInTransform` on a non-player, `OpResurrection` on a dead NPC and
/// on a pet whose owner has a proposal of their own pending.
#[test]
fn round10_small_legs() {
    const SUMMON: i32 = NPC_OID + 42;
    let mut world = world();
    assert!(!passes(
        &world,
        0,
        C::SkillAcquire {
            skill_id: 1013,
            has_learned: false
        }
    ));
    assert!(passes(
        &world,
        OTHER,
        C::SkillAcquire {
            skill_id: 1013,
            has_learned: false
        }
    ));
    assert!(!passes(
        &world,
        OTHER,
        C::Alignment {
            affect: AffectType::Both,
            chaotic: false
        }
    ));
    assert!(check_for_test(
        &world,
        MOB,
        0,
        &[C::CannotUseInTransform { transform_id: -1 }]
    ));

    kill(&mut world, MOB);
    assert!(passes(&world, MOB, C::Resurrection), "Java's fall-through");

    add_servitor(&mut world, SUMMON, OTHER);
    kill(&mut world, SUMMON);
    let request = |is_pet: bool| crate::model::ReviveRequest {
        reviver: CASTER,
        restore_percent: 0.0,
        hp_percent: 0,
        mp_percent: 0,
        cp_percent: 0,
        is_pet,
    };
    player_mut(&mut world, OTHER).revive_request = Some(request(false));
    assert!(passes(&world, SUMMON, C::Resurrection));
    player_mut(&mut world, OTHER).revive_request = Some(request(true));
    assert!(!passes(&world, SUMMON, C::Resurrection));
}
